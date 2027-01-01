use buadive_core::VoiceFeedbackMode;
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

/// How long the room and the microphone still carry our own words after the sound ends.
const ECHO_TAIL: Duration = Duration::from_millis(200);
/// Two phrases closer than this can end up in the same transcript.
const SAME_TALK: Duration = Duration::from_secs(3);

/// A voice that plays sound and must fall silent on a stop.
pub(crate) trait StopSpeech: Send + Sync {
    /// Silent once this returns. True when it was talking or about to.
    fn stop_speech(&self) -> bool;
}

#[derive(Debug, Clone)]
struct FeedbackState {
    mode: VoiceFeedbackMode,
    speaking: bool,
    /// Our latest words, normalized by `words`.
    spoken: Vec<String>,
    echo_suppress_until: Option<Instant>,
    cancel_count: u64,
    /// Set while a voice is audible, whatever `mode` says.
    voice: Option<u64>,
    /// When our latest voices started and ended, for sound that is examined late.
    sounds: VecDeque<(Instant, Option<Instant>)>,
    last_voice: u64,
    voices: Vec<Weak<dyn StopSpeech>>,
}

impl FeedbackState {
    fn audible(&self) -> bool {
        self.speaking
            || self.voice.is_some()
            || self.echo_suppress_until.is_some_and(|until| Instant::now() <= until)
    }

    fn end_sound(&mut self) {
        if let Some((_, end @ None)) = self.sounds.back_mut() {
            *end = Some(Instant::now());
        }
    }
}

/// Controls optional spoken feedback (DIVE2.md §Voice / AmphionLive).
///
/// Defaults strictly to `Silent`. When `Brief` or `Conversational` is explicitly enabled,
/// tracks an echo-suppression window to prevent self-triggering and immediately cancels
/// speech output on user barge-in without delaying desktop execution or listening.
///
/// The Fish Audio voice has its own switch in the settings, so it is tracked in every mode.
#[derive(Clone)]
pub struct SpeechFeedbackGuard {
    state: Arc<Mutex<FeedbackState>>,
}

impl Default for SpeechFeedbackGuard {
    fn default() -> Self {
        Self::new(VoiceFeedbackMode::Silent)
    }
}

impl SpeechFeedbackGuard {
    pub fn new(mode: VoiceFeedbackMode) -> Self {
        Self {
            state: Arc::new(Mutex::new(FeedbackState {
                mode,
                speaking: false,
                spoken: Vec::new(),
                echo_suppress_until: None,
                cancel_count: 0,
                voice: None,
                sounds: VecDeque::new(),
                last_voice: 0,
                voices: Vec::new(),
            })),
        }
    }

    pub fn mode(&self) -> VoiceFeedbackMode {
        self.state.lock().mode
    }

    pub fn set_mode(&self, mode: VoiceFeedbackMode) {
        let mut g = self.state.lock();
        g.mode = mode;
        if mode == VoiceFeedbackMode::Silent {
            g.speaking = false;
            g.echo_suppress_until = None;
        }
    }

    /// Formats a status/reply according to the active feedback mode (`None` when Silent).
    pub fn begin_utterance(&self, text: &str, estimated_duration_ms: u64) -> Option<String> {
        let mut g = self.state.lock();
        let clean = text.trim();
        if clean.is_empty() || g.mode == VoiceFeedbackMode::Silent {
            return None;
        }
        let spoken = match g.mode {
            VoiceFeedbackMode::Silent => return None,
            VoiceFeedbackMode::Brief => clean.chars().take(90).collect::<String>(),
            VoiceFeedbackMode::Conversational => clean.chars().take(280).collect::<String>(),
        };
        g.speaking = true;
        g.spoken = words(&spoken);
        // Hold a short 350ms post-playback echo tail so room reverb never self-triggers commands
        g.echo_suppress_until = Some(
            Instant::now() + Duration::from_millis(estimated_duration_ms.clamp(200, 12_000)) + ECHO_TAIL,
        );
        Some(spoken)
    }

    pub fn finish_utterance(&self) {
        let mut g = self.state.lock();
        g.speaking = false;
        g.echo_suppress_until = Some(Instant::now() + Duration::from_millis(260));
    }

    /// Adds a voice that `cancel_on_barge_in` has to silence.
    pub(crate) fn add_voice(&self, voice: Weak<dyn StopSpeech>) {
        let mut g = self.state.lock();
        g.voices.retain(|v| v.strong_count() > 0);
        g.voices.push(voice);
    }

    /// A voice starts reading `text` aloud, in any mode. Pass the returned id to `end_voice`.
    pub(crate) fn begin_voice(&self, text: &str) -> u64 {
        let mut g = self.state.lock();
        g.last_voice += 1;
        g.voice = Some(g.last_voice);
        // What was just said may still be on its way to the speech model, together with this.
        let follows = g.sounds.back().is_some_and(|(_, end)| end.is_none_or(|end| end.elapsed() < SAME_TALK));
        g.end_sound();
        g.sounds.push_back((Instant::now(), None));
        // Sound waits a few seconds at most before it is examined.
        while g.sounds.len() > 16 {
            g.sounds.pop_front();
        }
        if !follows {
            g.spoken.clear();
        }
        g.spoken.extend(words(text));
        let extra = g.spoken.len().saturating_sub(400);
        g.spoken.drain(..extra);
        g.last_voice
    }

    /// How many words of `heard` we did not say.
    pub(crate) fn foreign_words(&self, heard: &str) -> usize {
        let heard = words(heard);
        let share = OwnWords::find(&self.state.lock().spoken, &heard).share();
        heard.len() - (share * heard.len() as f32).round() as usize
    }

    /// `heard` stops in the middle of one of our words: "annulla" of "il compito è stato annullato".
    pub(crate) fn cut_short(&self, heard: &str) -> bool {
        let heard = words(heard);
        let Some(last) = heard.last().filter(|last| last.chars().count() >= 4) else { return false };
        let g = self.state.lock();
        !g.spoken.contains(last) && g.spoken.iter().any(|word| word.starts_with(last.as_str()))
    }

    /// Does nothing when a newer voice has started since.
    pub(crate) fn end_voice(&self, id: u64) {
        let mut g = self.state.lock();
        if g.voice == Some(id) {
            g.voice = None;
            g.end_sound();
            g.echo_suppress_until = Some(Instant::now() + ECHO_TAIL);
        }
    }

    /// Immediately cancels spoken output when the user interrupts / barges in.
    /// The sound has stopped when this returns.
    pub fn cancel_on_barge_in(&self) -> bool {
        // Not under the lock: a voice reports its end to this guard while it stops.
        let voices: Vec<_> = self.state.lock().voices.iter().filter_map(Weak::upgrade).collect();
        let stopped = voices.iter().filter(|voice| voice.stop_speech()).count() > 0;
        let mut g = self.state.lock();
        let was_speaking = g.speaking || stopped;
        g.speaking = false;
        g.echo_suppress_until = None;
        if was_speaking {
            g.cancel_count += 1;
        }
        was_speaking
    }

    pub fn is_speaking(&self) -> bool {
        let g = self.state.lock();
        g.speaking || g.voice.is_some()
    }

    /// True while our own words can reach the microphone, including the echo just after them.
    pub fn is_audible(&self) -> bool {
        self.state.lock().audible()
    }

    /// `is_audible` for sound that reached the microphone at `when`. While a sentence is being
    /// decoded the sound after it waits, so what is examined now may be older than our last word.
    pub(crate) fn was_audible(&self, when: Instant) -> bool {
        let g = self.state.lock();
        g.speaking || g.sounds.iter().any(|(start, end)| *start <= when && end.is_none_or(|end| when <= end + ECHO_TAIL))
    }

    /// Returns true if a heard transcript is likely echo of our own just-spoken output
    /// (never suppresses Stop / Cancel commands!).
    pub fn is_likely_self_echo(&self, heard: &str, is_stop_command: bool) -> bool {
        if is_stop_command || is_italian_stop(heard) || heard.trim().len() < 4 {
            return false;
        }
        let g = self.state.lock();
        g.audible() && OwnWords::find(&g.spoken, &words(heard)).share() >= 0.7
    }

    /// How much of `heard` are the latest words we spoke, from 0 to 1. Says nothing about when.
    pub(crate) fn own_share(&self, heard: &str) -> f32 {
        OwnWords::find(&self.state.lock().spoken, &words(heard)).share()
    }

    /// What the microphone heard after our own words: "fermati" in "ordine in consegna fermati".
    pub(crate) fn after_own_words(&self, heard: &str) -> String {
        let heard = words(heard);
        let own = OwnWords::find(&self.state.lock().spoken, &heard);
        heard[own.end..].join(" ")
    }

    /// `heard` without our own words at its beginning. What is cut is lost, so only two or more
    /// words that follow each other as we said them count.
    pub(crate) fn without_own_start<'a>(&self, heard: &'a str) -> &'a str {
        let own = same_start(&self.state.lock().spoken, &words(heard));
        if own < 2 {
            return heard;
        }
        let mut seen = 0;
        let mut inside = false;
        for (at, c) in heard.char_indices() {
            let letter = c.is_alphanumeric() || matches!(c, '\u{300}'..='\u{36f}');
            if letter && !inside {
                if seen == own {
                    return &heard[at..];
                }
                seen += 1;
            }
            inside = letter;
        }
        ""
    }
}

/// How many words of `heard` repeat a passage of `spoken`, from the first one on. The microphone may
/// miss a few words in between.
fn same_start(spoken: &[String], heard: &[String]) -> usize {
    let run = |from: usize| {
        let mut next = from;
        heard.iter().take_while(|word| {
            let near = &spoken[next.min(spoken.len())..(next + 4).min(spoken.len())];
            near.iter().position(|w| w == *word).inspect(|at| next += at + 1).is_some()
        }).count()
    };
    (0..spoken.len()).map(run).max().unwrap_or(0)
}

/// Lower-case words without accents or punctuation, so that a transcript compares equal to the
/// text that was read: "Perché l'ha già" and "perche l ha gia".
fn words(text: &str) -> Vec<String> {
    let folded: String = text
        .chars()
        .filter(|c| !matches!(c, '\u{300}'..='\u{36f}'))
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            _ => c,
        })
        .collect();
    folded.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// The part of a transcript that repeats what we said.
#[derive(Default)]
struct OwnWords {
    /// Letters in the words that are ours, and in all of them.
    letters: (usize, usize),
    /// Position after the last word that is ours.
    end: usize,
}

impl OwnWords {
    fn share(&self) -> f32 {
        if self.letters.1 == 0 { 0.0 } else { self.letters.0 as f32 / self.letters.1 as f32 }
    }

    /// Looks at one stretch of `spoken` at a time. A long reply contains the common words of any
    /// sentence somewhere, but not close together.
    fn find(spoken: &[String], heard: &[String]) -> Self {
        let (stretch, step) = (heard.len() * 2 + 8, heard.len().max(4));
        let mut best = Self { letters: (0, heard.iter().map(String::len).sum()), end: 0 };
        for start in (0..spoken.len()).step_by(step) {
            let stop = (start + stretch).min(spoken.len());
            let found = Self::in_stretch(&spoken[start..stop], heard);
            if found.letters.0 > best.letters.0 {
                best = found;
            }
            if stop == spoken.len() {
                break;
            }
        }
        best
    }

    /// Longest common subsequence of words.
    fn in_stretch(spoken: &[String], heard: &[String]) -> Self {
        let same = |h: usize, s: usize| {
            // The last word of a live transcript may still be incomplete.
            let cut = h + 1 == heard.len() && h > 0 && spoken[s].starts_with(&heard[h]);
            heard[h] == spoken[s] || cut
        };
        let columns = spoken.len() + 1;
        let mut longest = vec![0u16; (heard.len() + 1) * columns];
        for h in (0..heard.len()).rev() {
            for s in (0..spoken.len()).rev() {
                longest[h * columns + s] = if same(h, s) {
                    longest[(h + 1) * columns + s + 1] + 1
                } else {
                    longest[(h + 1) * columns + s].max(longest[h * columns + s + 1])
                };
            }
        }
        let mut pairs = Vec::new();
        let (mut h, mut s) = (0, 0);
        while h < heard.len() && s < spoken.len() {
            if same(h, s) {
                pairs.push((h, s));
                (h, s) = (h + 1, s + 1);
            } else if longest[(h + 1) * columns + s] >= longest[h * columns + s + 1] {
                h += 1;
            } else {
                s += 1;
            }
        }
        let mut own = vec![false; heard.len()];
        for &(h, _) in &pairs {
            own[h] = true;
        }
        // "14:30" is read as "quattordici e trenta": words next to one of our numbers are ours too.
        let mut mark_number = |heard_gap: std::ops::Range<usize>, spoken_gap: &[String]| {
            if heard_gap.len() <= 8 && spoken_gap.iter().any(|w| w.contains(|c: char| c.is_ascii_digit())) {
                own[heard_gap].fill(true);
            }
        };
        if let (Some(&(first_h, first_s)), Some(&(last_h, last_s))) = (pairs.first(), pairs.last()) {
            mark_number(0..first_h, &spoken[first_s.saturating_sub(2)..first_s]);
            for pair in pairs.windows(2) {
                mark_number(pair[0].0 + 1..pair[1].0, &spoken[pair[0].1 + 1..pair[1].1]);
            }
            mark_number(last_h + 1..heard.len(), &spoken[last_s + 1..(last_s + 3).min(spoken.len())]);
        }
        let letters = |only_own: bool| {
            heard.iter().zip(&own).filter(|(_, own)| **own || !only_own).map(|(w, _)| w.len()).sum()
        };
        // A word cut short is not proof enough here: "basta" also starts "bastano".
        let end = pairs.iter().rev().find(|(h, s)| heard[*h] == spoken[*s]).map_or(0, |(h, _)| h + 1);
        Self { letters: (letters(true), letters(false)), end }
    }
}

/// Words that stop everything, with what may follow each of them. They act before the sentence is
/// over, so "lascia stare", which can go on with "la prima riga", is left to the mode router.
const ITALIAN_STOPS: &[(&[&str], &[&str])] = &[
    (
        &["fermati", "fermatevi", "ferma", "fermo", "fermalo", "aspetta", "stop", "bloccati", "blocca", "termina", "pausa", "metti in pausa",
            "un attimo", "un attimino", "un momento", "un secondo", "no no no",
            "devi fermarti", "ti devi fermare", "puoi fermarti", "ti puoi fermare", "ti fermi", "mi fermi", "fermati ho detto", "stai fermo", "stai ferma",
            "resta fermo", "resta ferma", "frena", "alt", "fermiamoci", "stoppati", "bloccalo", "aspettami", "puoi smettere", "puoi smetterla", "puoi fermarti qui"],
        &[
            "un attimo", "un attimino", "un momento", "un momentino", "un secondo", "un minuto", "un po",
            "tutto", "tutto quanto", "qui", "li", "il mouse", "il cursore", "il puntatore", "il compito",
        ],
    ),
    (&["basta", "puo bastare"], &["cosi", "per ora", "per adesso", "per oggi", "parlare"]),
    (&["mi basta cosi", "cosi no", "non andare avanti", "smetti di parlare", "smetti di cliccare", "smetti di scrivere", "smettila di parlare", "smettila di cliccare", "smettila di scrivere"], &[]),
    (&["annulla", "interrompi", "smettila", "stoppa"], &["tutto", "tutto quanto", "il comando", "comando", "il compito", "l ultimo comando", "la richiesta", "l operazione", "operazione", "questa operazione", "l azione", "quello che stai facendo"]),
    (&["smetti", "interrompiti", "zitto", "zitta", "stai zitto", "stai zitta", "sta zitto", "sta zitta", "taci", "silenzio"], &[]),
];

/// What a user in a hurry forbids: "non mandarla", "non la mandare", "non comprare ancora niente".
/// "Non salvare" is left out, because it answers "Vuoi salvare le modifiche?".
const FORBIDDEN: &[&str] = &[
    "fare", "toccare", "continuare", "proseguire", "cliccare", "premere", "schiacciare", "inviare", "mandare", "spedire", "pubblicare", "cancellare", "eliminare",
    "pagare", "comprare", "acquistare", "confermare", "prenotare",
];
const AFTER_FORBIDDEN: &[&str] = &[
    "niente", "nulla", "piu", "piu niente", "piu nulla", "ancora", "ancora niente", "ancora nulla", "li", "la mail", "l email", "il messaggio", "il file", "quel pulsante",
];

/// How much of the text forbids something.
fn forbids(text: &str) -> Option<usize> {
    let rest = text.strip_prefix("non ")?;
    let rest = ["lo ", "la ", "li ", "le ", "l "].iter().find_map(|p| rest.strip_prefix(p)).unwrap_or(rest);
    let verb = rest.split(' ').next()?;
    let plain = FORBIDDEN.contains(&verb);
    let with_a_pronoun = || ["glielo", "gliela", "glieli", "gliele", "gli", "lo", "la", "li", "le"].iter().filter_map(|p| verb.strip_suffix(p)).any(|v| FORBIDDEN.iter().any(|f| f.strip_suffix('e') == Some(v)));
    let end = text.len() - rest.len() + verb.len();
    (plain || with_a_pronoun()).then_some(if end == text.len() { end } else { end + 1 })
}

/// Said before, between or after them without changing the meaning.
const AROUND_ITALIAN_STOPS: &[&str] = &[
    "ok", "okay", "va bene", "no", "dai", "ehi", "hey", "eh", "oh", "ah", "allora", "senti", "scusa", "grazie",
    "per favore", "per piacere", "ti prego", "subito", "ora", "adesso", "immediatamente", "ho detto",
    "ti ho detto", "ultron", "ma", "hai sbagliato", "stai sbagliando", "e sbagliato", "non cosi", "non quello", "non quella", "non va bene",
    "va bene cosi", "cosa fai", "che fai", "ma che fai", "cosa stai facendo", "che stai facendo", "che cosa stai facendo",
    "oddio", "cavolo", "accidenti", "mannaggia", "aiuto", "perfetto", "ottimo", "bene", "benissimo", "molto bene", "va benissimo", "bravo", "brava", "bravissimo", "bravissima", "grazie mille", "a posto",
    "tutto a posto", "faccio io", "lo faccio io", "la faccio io", "ci penso io", "continuo io", "finisco io", "fammi vedere", "fammi pensare", "fammi controllare",
    "per ora", "per adesso", "ho cambiato idea", "faccio da solo", "faccio da sola", "lascia fare a me", "lascia stare", "lascia perdere",
    "che hai sbagliato", "non e quello", "non e quella", "ho sbagliato", "ho sbagliato io", "mi sono sbagliato", "mi sono sbagliata",
];

/// Stops that may have an object: "ferma la musica", "annulla la riunione di domani".
const TAKE_AN_OBJECT: &[&str] = &["ferma", "mi fermi", "blocca", "annulla", "interrompi", "stoppa", "termina", "aspetta", "stop", "pausa", "metti in pausa"];

/// True when the whole phrase asks to stop: "fermati", "ok basta così", "no, aspetta un attimo".
/// "Annulla l'ordine 45" and "aspetta che si carichi" are requests.
pub fn is_italian_stop(raw: &str) -> bool {
    let heard = words(raw).join(" ");
    matches!(past_the_stops(&heard), (Some(_), ""))
}

/// Whether a part of the sentence begins with a verb that asks for something: "…, clicca su Salva".
fn orders(raw: &str) -> bool {
    const VERBS: &[&str] = &[
        "apri", "clicca", "cerca", "scrivi", "vai", "torna", "premi", "seleziona", "salva", "chiudi", "manda", "invia", "usa", "metti", "leggi", "scorri",
        "copia", "incolla", "trascina", "crea", "aggiungi", "prova", "riprova", "rifai", "ricomincia", "fai", "fammi", "dimmi", "spiega", "mostra", "trova",
        "passa", "sposta", "rinomina", "scarica", "compila", "inserisci", "scegli", "rispondi", "riassumi", "continua", "riparti", "togli", "cambia", "correggi",
        "programma", "paga", "compra", "lascia", "archivia", "elimina", "cancella", "prendi", "prenota", "controlla", "rimuovi", "sostituisci", "traduci",
        "confronta", "inoltra", "avvia", "chiama", "guarda", "ordina", "imposta", "stampa", "volevo", "voglio", "vorrei", "intendevo", "dovevi",
        "open", "click", "search", "write", "go", "close", "use", "press", "select", "save",
    ];
    let plain = |word: &str| VERBS.contains(&word) || ["melo", "mela", "lo", "la", "li", "le", "mi", "ci"].iter()
        .any(|end| word.strip_suffix(end).is_some_and(|verb| VERBS.contains(&verb)));
    raw.split([',', '.', ';', ':', '!', '?']).flat_map(|part| {
        let mut words = words(part);
        words.insert(0, "e".into());
        words.windows(2).filter(|w| matches!(w[0].as_str(), "e" | "ma" | "poi" | "invece" | "piuttosto" | "prima" | "solo" | "ora" | "adesso" | "anzi")).map(|w| w[1].clone()).collect::<Vec<_>>()
    }).any(|first| plain(&first))
}

/// Whether another part follows the one that forbids something: "non domani, dopodomani".
fn goes_on(raw: &str) -> bool {
    let parts: Vec<Vec<String>> = raw.split([',', '.', ';', ':']).map(words).collect();
    let Some(forbids) = parts.iter().rposition(|p| p.iter().any(|w| w == "non")) else { return false };
    parts[forbids + 1..].iter().any(|p| {
        let part = p.join(" ");
        // "Fermati, non farlo, grazie" adds nothing.
        !part.is_empty() && !past_the_stops(&part).1.is_empty() && !matches!(p[0].as_str(), "e" | "perche" | "hai" | "stai" | "sei" | "non")
    })
}

/// "Il destinatario è Marco", "la data è il 12 gennaio": the right value. "Il pulsante è un altro" only complains.
fn gives_a_value(raw: &str) -> bool {
    raw.split(" è ").skip(1).any(|said| {
        let said = ["il ", "la ", "l'"].iter().find_map(|p| said.strip_prefix(p)).unwrap_or(said);
        let ordinal = ["primo", "prima", "secondo", "seconda", "terzo", "terza", "quarto", "quarta", "ultimo", "ultima"].iter().any(|n| said.starts_with(n));
        ordinal || said.starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit())
    })
}

/// "Non Safari, Chrome": a name in the place of another. The transcript writes both with a capital.
fn swaps_a_name(raw: &str) -> bool {
    let capital = |s: &str| s.trim_start().starts_with(char::is_uppercase);
    let parts: Vec<&str> = raw.split(',').collect();
    parts.windows(2).any(|pair| {
        let said = pair[0].rsplit(['.', '!', '?']).next().unwrap_or("").trim();
        let named = said.split_once(' ').is_some_and(|(no, name)| no.eq_ignore_ascii_case("non") && capital(name));
        named && capital(pair[1])
    })
}

/// Whether a sentence that began with a stop goes on to ask for something: "ferma la musica",
/// "basta così, apri la posta". "Fermati, il pulsante è un altro" only says why.
pub fn asks_after_a_stop(raw: &str) -> bool {
    if is_italian_stop(raw) {
        return false;
    }
    if orders(raw) || swaps_a_name(raw) || gives_a_value(raw) || goes_on(raw) {
        return true;
    }
    const COMPLAINTS: &[&str] = &["non", "hai", "stai", "sta", "sei", "sbagli", "sbagliato", "sbagliata", "perche", "ti", "mi", "ho", "don"];
    const REASONS: &[&str] = &["il", "lo", "la", "i", "gli", "le", "l", "un", "una", "questo", "questa", "quello", "quella", "che", "quando", "se", "prima", "su", "li"];
    let heard = words(raw).join(" ");
    let (stop, rest) = past_the_stops(&heard);
    let first = rest.split(' ').next().unwrap_or("");
    let is = raw.split_whitespace().any(|w| matches!(w.trim_matches(|c: char| c.is_ascii_punctuation()).to_lowercase().as_str(), "è" | "e\u{300}"));
    // "Fermati, mi apri la posta?" asks. "Fermati, perché l'hai fatto?" complains.
    if raw.contains('?') && !["", "perche", "hai", "stai", "sta", "sei", "non"].contains(&first) {
        return true;
    }
    // "Aspetta, non quello, il secondo" says which one.
    // "Fermati, il secondo", "fermati, su Chrome", "fermati, mi serve la fattura di marzo"
    let short = !is && stop.is_some_and(|said| !said.starts_with("non ")) && rest.split(' ').count() <= 5 && matches!(first, "il" | "lo" | "la" | "l" | "i" | "gli" | "le" | "quello" | "quella" | "su" | "prima");
    if short || rest.starts_with("mi serv") || rest.starts_with("ho bisogno") {
        return true;
    }
    let another = ["non quello", "non quella"].iter().any(|p| heard.contains(p)) && !is
        && matches!(first, "il" | "lo" | "la" | "l" | "i" | "gli" | "le" | "quello" | "quella");
    if another {
        return true;
    }
    let wrong = ["hai sbagliato", "stai sbagliando", "non quello", "non quella", "non cosi"].iter().any(|p| heard.contains(p));
    if first.is_empty() || wrong || COMPLAINTS.contains(&first) || (first == "e" && is) {
        return false;
    }
    match stop {
        // "Aspetta che finisco" asks for nothing, "aspetta che si carichi e poi clicca" does.
        Some("aspetta") if first == "che" => rest.split(' ').any(|w| matches!(w, "e" | "poi")),
        // "Basta un clic su Avanti", "basta che apri la posta".
        Some("basta") if matches!(first, "che" | "un" | "una") => true,
        // "Non mandare la mail a Luca ma a Marco", "non eliminare tutto, solo i duplicati"
        Some(said) if said.starts_with("non ") => rest.split(' ').any(|w| matches!(w, "ma" | "bensi" | "invece")),
        Some(said) if !TAKE_AN_OBJECT.contains(&said) => !REASONS.contains(&first),
        _ => true,
    }
}

/// The last stop at the beginning of a sentence and what comes after it and its courtesies.
fn past_the_stops(heard: &str) -> (Option<&str>, &str) {
    let after = |text: &str, phrase: &str| -> Option<usize> {
        let rest = text.strip_prefix(phrase)?;
        if rest.is_empty() { Some(phrase.len()) } else { rest.starts_with(' ').then_some(phrase.len() + 1) }
    };
    let longest = |text: &str, phrases: &[&str]| phrases.iter().filter_map(|p| after(text, p)).max();
    let mut rest = heard;
    let mut stop = None;
    while !rest.is_empty() {
        let found = ITALIAN_STOPS.iter().find_map(|(stops, tails)| Some((longest(rest, stops)?, *tails)))
            .or_else(|| forbids(rest).map(|n| (n, AFTER_FORBIDDEN)));
        if let Some((n, tails)) = found {
            stop = Some(rest[..n].trim_end());
            rest = &rest[n..];
            rest = &rest[longest(rest, tails).unwrap_or(0)..];
        } else if let Some(n) = longest(rest, AROUND_ITALIAN_STOPS) {
            rest = &rest[n..];
        } else {
            break;
        }
    }
    (stop, rest)
}

#[cfg(test)]
pub(crate) mod test_voice {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// A voice without sound that counts how often it was told to stop.
    pub(crate) struct TestVoice {
        pub(crate) guard: SpeechFeedbackGuard,
        inner: Arc<Voice>,
    }

    struct Voice {
        guard: SpeechFeedbackGuard,
        id: Mutex<Option<u64>>,
        stops: AtomicU64,
    }

    impl StopSpeech for Voice {
        fn stop_speech(&self) -> bool {
            self.stops.fetch_add(1, Ordering::Relaxed);
            self.id.lock().take().inspect(|id| self.guard.end_voice(*id)).is_some()
        }
    }

    impl TestVoice {
        pub(crate) fn silent() -> Self {
            Self::on(SpeechFeedbackGuard::default())
        }

        pub(crate) fn on(guard: SpeechFeedbackGuard) -> Self {
            let inner = Arc::new(Voice { guard: guard.clone(), id: Mutex::new(None), stops: AtomicU64::new(0) });
            let voice: Weak<Voice> = Arc::downgrade(&inner);
            guard.add_voice(voice);
            Self { guard, inner }
        }

        pub(crate) fn speaking(text: &str) -> Self {
            let voice = Self::silent();
            voice.speak(text);
            voice
        }

        pub(crate) fn speak(&self, text: &str) {
            *self.inner.id.lock() = Some(self.guard.begin_voice(text));
        }

        pub(crate) fn finish(&self) {
            if let Some(id) = self.inner.id.lock().take() {
                self.guard.end_voice(id);
            }
        }

        pub(crate) fn stops(&self) -> u64 {
            self.inner.stops.load(Ordering::Relaxed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_voice::TestVoice;
    use super::*;

    #[test]
    fn defaults_to_silent_suppresses_self_echo_and_cancels_on_barge_in() {
        let guard = SpeechFeedbackGuard::default();
        assert_eq!(guard.mode(), VoiceFeedbackMode::Silent);
        assert!(guard.begin_utterance("Draft ready", 800).is_none());

        guard.set_mode(VoiceFeedbackMode::Brief);
        assert_eq!(
            guard.begin_utterance("Opened YouTube and found Popular", 800).as_deref(),
            Some("Opened YouTube and found Popular")
        );
        assert!(guard.is_speaking());
        assert!(guard.is_likely_self_echo("opened youtube", false));
        // Stop is NEVER suppressed as self-echo!
        assert!(!guard.is_likely_self_echo("stop", true));

        assert!(guard.cancel_on_barge_in());
        assert!(!guard.is_speaking());
        assert!(!guard.is_likely_self_echo("opened youtube", false));
    }

    #[test]
    fn a_voice_is_tracked_and_silenced_in_silent_mode_too() {
        let voice = TestVoice::speaking("Ho aperto la posta");
        let guard = &voice.guard;
        assert_eq!(guard.mode(), VoiceFeedbackMode::Silent);
        // Reloading the voice settings sets the mode again while the voice is talking.
        guard.set_mode(VoiceFeedbackMode::Silent);
        assert!(guard.is_speaking() && guard.is_audible());
        assert!(guard.is_likely_self_echo("ho aperto la posta", false));

        assert!(guard.cancel_on_barge_in());
        assert_eq!(voice.stops(), 1);
        assert!(!guard.is_speaking() && !guard.is_audible());
        assert!(!guard.is_likely_self_echo("ho aperto la posta", false));
        assert!(!guard.cancel_on_barge_in(), "nothing left to silence");
    }

    #[test]
    fn the_end_of_an_older_voice_does_not_hide_the_newer_one() {
        let guard = SpeechFeedbackGuard::default();
        let first = guard.begin_voice("Passo a Ultron");
        let second = guard.begin_voice("Apro Blender");
        guard.end_voice(first);
        assert!(guard.is_speaking());
        guard.end_voice(second);
        assert!(!guard.is_speaking());
        assert!(guard.is_audible(), "the echo outlives the sound");
    }

    #[test]
    fn a_dropped_voice_is_forgotten() {
        let guard = SpeechFeedbackGuard::default();
        drop(TestVoice::on(guard.clone()));
        assert!(!guard.cancel_on_barge_in());
        let voice = TestVoice::on(guard.clone());
        assert_eq!(guard.state.lock().voices.len(), 1);
        guard.cancel_on_barge_in();
        assert_eq!(voice.stops(), 1);
    }

    #[test]
    fn echo_is_recognized_across_accents_punctuation_and_partial_words() {
        let voice = TestVoice::speaking(
            "Perché l'ordine QX-7140 è già in consegna a Via S. Pietro 45 alle 14:30: più tardi ti avviso.",
        );
        for heard in [
            "perche l'ordine",
            "Perché l’ordine",
            "PERCHÉ L'ORDINE È GIÀ IN CONSEGNA.",
            "perche\u{301} l'ordine",
            "già in conseg",
            "consegna a via San Pietro quarantacinque alle quattordici e trenta",
            "piu tardi ti avv",
        ] {
            assert!(voice.guard.is_likely_self_echo(heard, false), "{heard}");
        }
        for heard in ["apri la posta", "manda un messaggio a Pietro", "sì", "no", "è in ritardo il treno di oggi"] {
            assert!(!voice.guard.is_likely_self_echo(heard, false), "{heard}");
        }
    }

    #[test]
    fn a_request_is_not_echo_because_its_words_are_scattered_in_a_long_reply() {
        let filler = "nella nota di lunedì trovi il riepilogo completo del progetto con tutte le scadenze ".repeat(6);
        let voice = TestVoice::speaking(&format!("Apri quando vuoi. {filler} La cartella è pronta. {filler} Clienti."));
        assert!(!voice.guard.is_likely_self_echo("apri la cartella clienti", false));
        assert!(voice.guard.is_likely_self_echo("trovi il riepilogo completo del progetto", false));
    }

    #[test]
    fn a_stop_is_never_echo_even_when_we_said_the_same_words() {
        let voice = TestVoice::speaking("Per interrompermi dimmi fermati, basta così oppure stop.");
        for heard in ["fermati", "Basta così.", "stop", "ok basta"] {
            assert!(!voice.guard.is_likely_self_echo(heard, false), "{heard}");
        }
        assert!(voice.guard.is_likely_self_echo("per interrompermi dimmi fermati", false));
    }

    #[test]
    fn words_after_our_own_are_kept_apart() {
        let voice = TestVoice::speaking("Ordine QX-7140 in consegna, bastano due minuti.");
        for (heard, after) in [
            ("ordine in consegna fermati", "fermati"),
            ("Ordine cuics 7140 in consegna, basta così!", "basta cosi"),
            ("in consegna basta", "basta"),
            ("ordine in consegna", ""),
            ("fermati", "fermati"),
        ] {
            assert_eq!(voice.guard.after_own_words(heard), after, "{heard}");
        }
    }

    #[test]
    fn our_words_are_cut_from_the_start_of_a_request_only_when_they_are_surely_ours() {
        let voice = TestVoice::speaking("Sì, ti sento. Dimmi pure cosa vuoi che faccia. Ho chiuso la cartella Clienti.");
        for (heard, rest) in [
            ("Sì, ti sento. Dimmi pure, apri Safari e cerca il meteo.", "apri Safari e cerca il meteo."),
            ("sì ti sento perché è già lunedì", "perché è già lunedì"),
            ("Sì, ti sento. Dimmi pure.", ""),
            // The user names something that we have just named too.
            ("Apri la cartella fornitori", "Apri la cartella fornitori"),
            ("Apri Safari", "Apri Safari"),
        ] {
            assert_eq!(voice.guard.without_own_start(heard), rest, "{heard}");
        }
    }

    #[test]
    fn sound_examined_late_is_judged_by_when_it_was_heard() {
        let before = Instant::now();
        let voice = TestVoice::speaking("Ho aperto la posta");
        let during = Instant::now();
        assert!(!voice.guard.was_audible(before - Duration::from_millis(1)));
        assert!(voice.guard.was_audible(during));
        voice.finish();
        let end = Instant::now();
        assert!(voice.guard.was_audible(end + ECHO_TAIL / 2));
        assert!(!voice.guard.was_audible(end + ECHO_TAIL * 2));
        assert!(voice.guard.was_audible(during), "still true long after");
    }

    #[test]
    fn italian_stops_are_whole_phrases() {
        for text in [
            "fermati", "Fermati!", "FERMATI", "fèrmati", "basta", "aspetta", "annulla", "stop", "ferma", "Fermo!",
            "ok fermati", "Okay, stop.", "basta così", "Basta cosi.", "ora basta", "fermati subito",
            "aspetta un attimo", "Aspetta un po'", "no no, aspetta", "No, aspetta, fermati!", "stop stop stop",
            "annulla tutto", "Ultron, fermati", "ehi Ultron, basta", "fermati per favore", "va bene, basta così, grazie",
            "ti ho detto basta", "bloccati", "blocca tutto", "fermalo", "non farlo", "smetti di parlare", "basta parlare", "non cliccare",
            "fermati, non inviare", "termina",
            "fermati, hai sbagliato", "no aspetta, hai sbagliato", "ma basta", "devi fermarti", "sta zitto", "Pausa.", "annulla l'operazione",
            "cosa fai, fermati", "Che stai facendo? Fermati!", "va bene così basta", "non continuare", "non andare avanti", "metti in pausa",
            "un attimo", "no no no", "annulla il comando", "ferma il mouse",
            "Non mandarglielo", "Cavolo, fermati!", "Fermiamoci", "Puoi smettere", "Fermati, non farlo, grazie", "Stai fermo", "Non toccare niente", "Non fare niente", "Ti fermi?", "Per ora basta così", "Alt, fermati", "non la inviare", "non comprare ancora niente",
            "Fermati, ho cambiato idea", "Fermati, faccio da solo", "smettila di cliccare", "Fermati, lascia stare",
            "non mandarla", "non inviarla", "Non mandare la mail!", "non eliminare", "non pagare", "non comprare", "non lo fare", "Oddio, fermati!", "può bastare",
            "Basta così, perfetto.", "basta così, bravo", "Fermati, faccio io.", "Aspetta, fammi vedere.", "Stop, va benissimo.",
            "fermati, è sbagliato", "interrompi", "smettila", "Silenzio.", "stai zitto", "taci", "ho detto smetti", "basta cosi\u{300}",
        ] {
            assert!(is_italian_stop(text), "{text}");
        }
        for text in [
            "", "ok", "no", "grazie", "no grazie", "va bene così", "annulla l'ordine 45", "aspetta che si carichi",
            "aspetta che si carichi e poi clicca", "non fermarti", "non annullare", "basta che clicchi",
            "ferma la musica", "fermata dell'autobus", "stoppa il timer", "fermati quando hai finito",
            "apri basta.it", "scrivi basta così a Marco", "bastano due minuti", "stop the music", "annullalo domani", "smetti di scrollare",
            "silenzia le notifiche", "lascia stare la prima riga",
            "un attimo fa ho aperto Safari", "cosa fai", "perfetto", "fammi vedere", "faccio io", "non salvare", "non farti problemi", "per ora", "lascia stare", "non pagare l'F24 entro domani cosa comporta?", "metti in pausa la musica", "no no", "aspetta cinque secondi", "stop motion", "termina la partita", "blocca lo schermo", "non cliccare su annulla ma su ok",
            "non inviare la mail a Marco", "pausa caffè alle dieci", "hai sbagliato", "ma dai", "annulla l'operazione di domani in banca",
        ] {
            assert!(!is_italian_stop(text), "{text}");
        }
    }

    #[test]
    fn a_sentence_that_goes_on_after_a_stop_is_a_request_or_a_complaint() {
        for text in [
            "Ferma la musica", "annulla la riunione di domani", "Aspetta che si carichi e poi clicca Avanti", "blocca lo schermo",
            "Basta così, apri la posta.", "Fermati e apri Safari", "stop the music", "cancel the meeting", "termina la partita",
            "Aspetta, non quello, il secondo.", "Fermati, non Safari, Chrome.", "Fermati, mi apri la posta?", "Aspetta, che ore sono?",
            "Non mandare la mail adesso, programmala per domani", "Non pagare con la carta, paga con PayPal", "Non comprare niente, solo dimmi il prezzo",
            "Fermati, non quello rosso, quello blu", "Aspetta, non domani, dopodomani", "Fermati, hai sbagliato, volevo la fattura di marzo",
            "Fermati, il secondo", "Fermati, su Chrome", "Fermati, mi serve la fattura di marzo", "Fermati, non è quello, è il secondo", "Fermati, il destinatario è Marco", "Fermati, la data è il 12 gennaio", "Non mandarla oggi, domani", "Mi fermi la musica",
            "Non mandarla, lasciala nelle bozze", "Non mandare la mail a Luca, a Marco", "Non eliminare tutto, solo i duplicati", "Aspetta, prima salva",
            "Aspetta, fammi vedere le mail di ieri", "Basta un clic su Avanti", "Non mandare la mail a Luca ma a Marco",
            "Fermati, hai sbagliato, clicca su Salva", "Aspetta, non aprire Safari, apri Chrome", "Non inviare la mail, salvala nelle bozze",
            "Stop, ho cambiato idea, cerca i voli per Roma", "metti in pausa la musica",
            "aspetta un attimo, apri prima la posta", "basta che clicchi su OK", "interrompi il download",
        ] {
            assert!(asks_after_a_stop(text), "{text}");
        }
        for text in [
            "Fermati", "fermati, hai sbagliato", "Basta, non mandare quella mail", "non cliccare su Invia", "aspetta che finisco",
            "Fermati, il pulsante è un altro", "Fermati, è troppo tardi", "fermati quando hai finito", "aspetta, stai cliccando altrove", "",
        ] {
            assert!(!asks_after_a_stop(text), "{text}");
        }
    }
}
