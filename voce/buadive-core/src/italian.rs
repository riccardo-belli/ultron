//! Italian commands that need no model, mapped onto the English ones the local matchers know.
//!
//! "Aprimi WhatsApp" takes a second or two when a model has to read it, and no time here. Only the
//! matchers use the result: the model always receives the user's own words. A name that nothing on
//! this computer answers to is passed on as it is, and the matchers then leave it to the model.

/// Whole requests, without accents and apostrophes.
const PHRASES: &[(&str, &[&str])] = &[
    ("go back", &["indietro", "torna indietro", "vai indietro", "pagina precedente", "torna alla pagina precedente", "vai alla pagina precedente"]),
    ("go forward", &["vai avanti di una pagina", "pagina successiva", "vai alla pagina successiva"]),
    ("refresh page", &["ricarica", "ricarica la pagina", "aggiorna la pagina", "ricarica questa pagina"]),
    ("close tab", &["chiudi la scheda", "chiudi questa scheda", "chiudi scheda", "chiudi il tab", "chiudi questo tab"]),
    ("new tab", &["nuova scheda", "apri una nuova scheda", "apri nuova scheda", "apri una scheda nuova", "nuovo tab", "apri un nuovo tab"]),
    ("next tab", &["scheda successiva", "prossima scheda", "vai alla scheda successiva", "vai alla prossima scheda"]),
    ("previous tab", &["scheda precedente", "torna alla scheda precedente", "vai alla scheda precedente", "torna alla scheda di prima"]),
    ("reopen closed tab", &["riapri la scheda", "riapri lultima scheda", "riapri la scheda chiusa", "riapri la scheda che ho chiuso"]),
    ("undo", &["annulla lultima modifica", "annulla la modifica", "annulla lultima azione"]),
    ("redo", &["ripeti la modifica", "ripristina la modifica"]),
    ("copy", &["copia", "copialo", "copiala", "copia questo", "copia il testo"]),
    ("paste", &["incolla", "incollalo", "incollala", "incolla qui"]),
    ("select all", &["seleziona tutto"]),
    ("save", &["salva il file", "salva il documento", "salva questo file"]),
    ("zoom in", &["ingrandisci", "ingrandisci la pagina", "aumenta lo zoom"]),
    ("zoom out", &["rimpicciolisci", "rimpicciolisci la pagina", "riduci lo zoom", "diminuisci lo zoom"]),
    ("reset zoom", &["zoom normale", "ripristina lo zoom"]),
    ("find on page", &["cerca nella pagina", "cerca in questa pagina"]),
    ("press enter", &["premi invio", "dai invio", "schiaccia invio"]),
    ("press escape", &["premi esc", "premi escape"]),
    ("volume up", &["alza il volume", "alza volume", "aumenta il volume", "alza laudio", "piu volume"]),
    ("volume down", &["abbassa il volume", "abbassa volume", "diminuisci il volume", "riduci il volume", "abbassa laudio", "meno volume"]),
    ("mute", &["togli laudio", "silenzia laudio", "togli il volume", "azzera il volume"]),
    ("unmute", &["riattiva laudio", "rimetti laudio"]),
    ("next track", &["prossima canzone", "canzone successiva", "canzone dopo", "metti la prossima canzone", "metti la prossima", "brano successivo", "prossimo brano", "salta la canzone", "salta questa canzone"]),
    ("previous track", &["canzone precedente", "brano precedente", "torna alla canzone di prima", "rimetti la canzone di prima"]),
    ("pause", &["pausa", "metti in pausa", "metti pausa", "mettilo in pausa", "pausa il video", "metti in pausa il video", "metti in pausa la musica", "ferma il video"]),
    ("play", &["play", "fai play", "fai ripartire il video", "riprendi il video", "fai ripartire la musica", "riprendi la musica", "metti play"]),
    ("fullscreen", &["schermo intero", "metti a schermo intero", "mettilo a schermo intero", "metti il video a schermo intero", "a tutto schermo", "metti a tutto schermo", "mettilo a tutto schermo"]),
    ("exit fullscreen", &["esci dallo schermo intero", "esci da schermo intero", "togli lo schermo intero"]),
    ("minimize window", &["riduci a icona", "riduci la finestra", "minimizza", "minimizza la finestra", "minimizza questa finestra"]),
    ("maximize window", &["ingrandisci la finestra", "massimizza", "massimizza la finestra"]),
    ("scroll down", &["scorri", "torna giu", "scorri giu", "scorri in giu", "scorri verso il basso", "scorri in basso", "scorri la pagina", "vai giu", "vai in giu", "vai piu giu", "vai piu in giu", "scendi", "scendi giu", "piu giu", "piu in basso", "scrolla", "scrolla giu", "scrolla in giu", "scrolla verso il basso", "scorri ancora", "scendi ancora", "ancora giu"]),
    ("scroll down a bit", &["scorri un po", "scorri un po giu", "scendi un po", "vai un po giu", "vai un po piu giu", "un po piu giu", "scorri un po piu giu", "scorri un po in giu", "scendi un po di piu", "scorri un pochino", "scorri un po verso il basso"]),
    ("scroll up", &["torna su", "torna piu su", "scorri su", "scorri in su", "scorri verso lalto", "scorri in alto", "vai su", "vai in su", "vai piu su", "vai piu in su", "sali", "risali", "piu su", "piu in alto", "scrolla su", "scrolla in su", "scrolla verso lalto", "ancora su"]),
    ("scroll up a bit", &["scorri un po su", "sali un po", "vai un po su", "vai un po piu su", "un po piu su", "scorri un po piu su", "scorri un po in su", "scorri un po verso lalto"]),
    ("scroll to the top", &["vai in cima", "torna in cima", "vai allinizio", "torna allinizio", "vai allinizio della pagina", "torna su in cima", "vai in cima alla pagina", "torna in cima alla pagina"]),
    ("scroll to the bottom", &["vai in fondo", "vai alla fine", "vai alla fine della pagina", "scorri fino in fondo", "vai in fondo alla pagina", "scendi fino in fondo"]),
];

const OPEN: &[&str] = &[
    "apri", "aprimi", "aprire", "aprirmi", "apra", "aprili", "apriamo", "apriti", "avvia", "avviami", "avviare", "lancia", "lanciami",
    "fai partire", "fammi partire", "fammi aprire", "mi apri", "mi apra", "mi avvii", "mi lanci", "tu apra", "tu mi apra", "tu apri",
    "vai su", "vai sul", "vai sulla", "vai sullapp", "vai in", "vai nel", "vai nella", "vai a", "vai al", "vai alla",
    "andiamo su", "andiamo a", "andare su", "portami su", "portami a", "portami al", "portami alla", "portami in",
    "entra su", "entra in", "entra nel", "entra nella", "mostrami", "fammi vedere", "passa a", "passa su",
];

const RETURN: &[&str] = &[
    "torna a", "torna al", "torna alla", "torna su", "torna sul", "torna sulla", "torna in", "ritorna a", "ritorna su", "ritorna al",
    "torniamo a", "torniamo su", "ritorniamo su",
];

const CLICK: &[&str] = &[
    "clicca su", "clicca sul", "clicca sulla", "clicca sullo", "clicca il", "clicca la", "clicca", "cliccami su", "cliccare su", "fai clic su",
    "fai clic sul", "fai clic sulla", "fai click su", "fai click sul", "fai click sulla", "premi su", "premi sul", "premi il", "premi la",
    "premi", "schiaccia il", "schiaccia la", "schiaccia su", "schiaccia", "seleziona il", "seleziona la", "seleziona",
];

/// "Apri la chat con papà". What is left is a name.
const CHAT: &[&str] = &[
    "la chat con", "la chat di", "la chat del", "la chat della", "la chat", "chat con", "chat di", "la conversazione con",
    "la conversazione di", "conversazione con", "i messaggi di", "i messaggi con", "il gruppo", "la chat di gruppo",
];

/// Names that the matchers know in English.
const TARGETS: &[(&str, &[&str])] = &[
    ("downloads", &["download", "downloads", "i download", "scaricati", "cartella download", "cartella scaricati", "la cartella download", "la cartella dei download"]),
    ("documents", &["documenti", "i documenti", "cartella documenti", "la cartella documenti"]),
    ("desktop", &["scrivania", "la scrivania", "il desktop", "desktop"]),
    ("pictures folder", &["cartella immagini", "la cartella immagini"]),
    ("file explorer", &["il finder", "finder"]),
    ("browser", &["browser", "il browser"]),
    ("youtube", &["youtube", "you tube", "iutub", "iutube"]),
    ("whatsapp", &["whatsapp", "whats app", "watsapp", "wazzap", "uozzap", "wapp"]),
    ("gmail", &["gmail", "gimail"]),
    ("google", &["google"]),
    ("google drive", &["google drive"]),
    ("google docs", &["google docs", "google documenti"]),
    ("google sheets", &["google sheets", "google fogli"]),
    ("google calendar", &["google calendar"]),
    ("google maps", &["google maps"]),
    ("chatgpt", &["chatgpt", "chat gpt", "ciat gpt"]),
    ("linkedin", &["linkedin", "linked in"]),
    ("github", &["github", "git hub"]),
];

/// Said before the request, and carrying nothing. Longer ones first.
const LEADING: &[&str] = &[
    "vorrei che tu mi", "vorrei che tu", "vorrei che mi", "vorrei che", "voglio che tu mi", "voglio che tu", "voglio che mi", "voglio che",
    "ho bisogno che tu", "ho bisogno che", "ho bisogno di", "ti va di", "riesci ad", "riesci a", "mi fai il favore di", "fammi il favore di",
    "mi puoi", "mi potresti", "mi sai", "mi riesci a", "puoi", "potresti", "vorrei", "voglio", "per favore", "per piacere", "per cortesia",
    "dai", "allora", "adesso", "ora", "ok", "okay", "oh", "eh", "ehi", "ehm", "beh", "bene", "ecco", "senti", "ascolta", "scusa", "scusami",
    "si", "no", "poi", "e", "ma", "quindi", "intanto", "subito", "ultron", "ciao", "perfetto", "grazie", "hey", "un attimo",
];

const TRAILING: &[&str] = &[
    "per favore", "per piacere", "per cortesia", "grazie", "grazie mille", "adesso", "ora", "subito", "un attimo", "dai", "ultron",
    "sul mac", "sul computer", "per me",
];

/// Said at the start of a name: "apri lapp WhatsApp", "vai sul sito di Repubblica".
const ARTICLES: &[&str] = &[
    "lapplicazione di", "lapplicazione", "lapp di", "lapp", "app", "il programma", "il sito di", "il sito della", "il sito del", "il sito", "sito di",
    "la cartella", "la pagina di", "la finestra di", "il", "lo", "la", "i", "gli", "le", "un", "una", "uno",
];

/// A word that leaves something to say. A pause after one of these is not the end.
const OPEN_ENDED: &[&str] = &[
    "a", "ad", "al", "allo", "alla", "ai", "agli", "alle", "di", "del", "dello", "della", "dei", "degli", "delle", "da", "dal", "dalla", "dai", "dalle",
    "in", "nel", "nello", "nella", "nei", "negli", "nelle", "con", "su", "sul", "sullo", "sulla", "sui", "sugli", "sulle", "per", "tra", "fra",
    "il", "lo", "la", "i", "gli", "le", "un", "uno", "una", "e", "ed", "o", "oppure", "ma", "che", "se", "come", "quando", "perche", "poi", "quindi",
    "mi", "ti", "ci", "vi", "si", "non", "piu", "questo", "questa", "quel", "quella", "mio", "mia", "tuo", "tua", "suo", "sua", "cioe", "allora",
    "voglio", "vorrei", "puoi", "potresti", "devi", "fammi", "dimmi", "apri", "aprimi", "cerca", "cercami", "scrivi", "scrivimi", "manda", "mandami",
    "trova", "trovami", "leggi", "leggimi", "metti", "mettimi", "vai", "clicca", "ehm", "eh", "tipo", "ultron", "ok", "adesso", "ora",
];

/// Lower case, without accents. The apostrophe goes, so "l'app" is "lapp".
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'á' | 'â' | 'ä' => out.push('a'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ò' | 'ó' | 'ô' | 'ö' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            '\'' | '’' | '‘' => {}
            _ => out.push(c),
        }
    }
    out
}

/// The words, with the dots of "repubblica.it" kept.
fn words(raw: &str) -> Vec<String> {
    let folded = fold(raw);
    let mut words: Vec<String> = folded
        .split(|c: char| !(c.is_alphanumeric() || matches!(c, '.' | '&' | '+' | '-' | '_' | '/' | ':')))
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '+'))
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect();
    // "Aprimi, aprimi YouTube"
    words.dedup();
    words
}

/// `rest` after the whole words of `prefix`.
fn after<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(prefix)?;
    if rest.is_empty() { Some(rest) } else { rest.strip_prefix(' ') }
}

/// The longest of `prefixes` wins, so "vai sulla" is not "vai su" and a stray "lla".
fn strip<'a>(text: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes.iter().filter_map(|prefix| after(text, prefix)).min_by_key(|rest| rest.len())
}

fn without_courtesies(mut text: &str) -> &str {
    loop {
        let before = text;
        if let Some(rest) = strip(text, LEADING).filter(|rest| !rest.is_empty()) {
            text = rest;
        }
        for tail in TRAILING {
            if let Some(rest) = text.strip_suffix(tail).and_then(|rest| rest.strip_suffix(' ')) {
                text = rest;
            }
        }
        if text == before {
            return text;
        }
    }
}

fn lookup(table: &[(&'static str, &[&str])], text: &str) -> Option<&'static str> {
    table.iter().find(|(_, forms)| forms.contains(&text)).map(|(english, _)| *english)
}

/// What the user calls it, or the English name when the matchers have one.
fn name(text: &str) -> Option<String> {
    let mut text = text.trim();
    if let Some(known) = lookup(TARGETS, text) {
        return Some(known.into());
    }
    while let Some(rest) = strip(text, ARTICLES).filter(|rest| !rest.is_empty()) {
        text = rest;
        if let Some(known) = lookup(TARGETS, text) {
            return Some(known.into());
        }
    }
    (!text.is_empty()).then(|| text.to_owned())
}

/// More than one thing to do, or something to work out: only a model can read it.
fn is_simple(name: &str) -> bool {
    let words: Vec<&str> = name.split(' ').collect();
    words.len() <= 5
        && !words.iter().any(|w| matches!(*w, "e" | "ed" | "poi" | "che" | "dove" | "come" | "quando" | "per" | "tutti" | "tutte" | "ultimo" | "ultima"
            | "lultimo" | "lultima" | "primo" | "prima" | "secondo" | "seconda" | "terzo" | "terza" | "quello" | "quella" | "questo" | "questa" | "altro" | "altra" | "nuovo" | "nuova"))
}

/// The English command for a complete Italian one: "Mi apri WhatsApp, per favore?" is "open whatsapp".
/// `None` when it is anything else.
pub fn command(raw: &str) -> Option<String> {
    let all = words(raw).join(" ");
    if let Some(english) = lookup(PHRASES, &all) {
        return Some(english.into());
    }
    let text = without_courtesies(&all);
    if let Some(english) = lookup(PHRASES, text) {
        return Some(english.into());
    }
    if let Some((what, site)) = search(text) {
        return Some(format!("search {site} for {what}"));
    }
    if let Some(what) = ["su youtube", "da youtube"].iter().find_map(|site| text.strip_suffix(site)).and_then(|head| {
        strip(head.trim_end(), &["metti", "mettimi", "fammi sentire", "fammi ascoltare", "riproduci", "fai partire", "fammi vedere"])
    }) {
        let what = strip(what, ARTICLES).unwrap_or(what);
        return (what.len() >= 2).then(|| format!("play {what} on youtube"));
    }
    if let Some(rest) = strip(text, RETURN) {
        // A longer one is not the name of a window: "torna a lavorare sul documento".
        return name(rest).filter(|n| is_simple(n) && n.split(' ').count() <= 2).map(|n| format!("go back to {n}"));
    }
    let opened = strip(text, OPEN);
    if let Some(who) = opened.or_else(|| strip(text, CLICK)).and_then(|rest| strip(rest, CHAT)) {
        let who = strip(who, ARTICLES).filter(|rest| !rest.is_empty()).unwrap_or(who);
        return (!who.is_empty() && is_simple(who)).then(|| format!("open chat {who}"));
    }
    if let Some(rest) = opened {
        return name(rest).filter(|n| is_simple(n)).map(|n| format!("open {n}"));
    }
    let rest = strip(text, CLICK)?;
    let rest = strip(rest, &["il pulsante", "pulsante", "il bottone", "bottone", "il tasto", "tasto", "il link", "link", "la voce", "la scheda"]).unwrap_or(rest);
    let rest = strip(rest, &["di", "con scritto", "il", "lo", "la"]).unwrap_or(rest);
    (!rest.is_empty() && is_simple(rest)).then(|| format!("click {rest}"))
}

/// "Cerca ristoranti a Trastevere su Google": what, and where.
fn search(text: &str) -> Option<(&str, &'static str)> {
    let rest = strip(text, &["cerca", "cercami", "cercare", "fai una ricerca", "fammi una ricerca"])?;
    for (site, english) in [("su google", "google"), ("su youtube", "youtube"), ("su you tube", "youtube"), ("su internet", "google"), ("sul web", "google")] {
        let what = rest.strip_suffix(site).map(str::trim).or_else(|| after(rest, site));
        if let Some(what) = what.map(|what| strip(what, &["di", "su"]).unwrap_or(what)).filter(|what| what.len() >= 2) {
            return Some((what, english));
        }
    }
    None
}

/// A yes, a no or a word as short, said to a question or to stop what is being read.
pub fn is_answer(raw: &str) -> bool {
    matches!(plain(raw).as_str(), "si" | "no" | "ok" | "okay" | "certo" | "esatto" | "va bene" | "daccordo" | "giusto" | "conferma" | "confermo"
        | "annulla" | "procedi" | "vai" | "manda" | "mandala" | "mandalo" | "invia" | "fallo" | "si si" | "no no" | "si grazie" | "no grazie"
        | "ok grazie" | "va bene grazie" | "si dai" | "ok vai" | "ma no" | "ma si"
        | "continua" | "riprendi" | "prosegui" | "vai avanti" | "si continua" | "ok continua")
}

/// Whether the words begin with something to do: "apri la posta e leggi il primo messaggio".
pub fn begins_request(raw: &str) -> bool {
    const VERBS: &[&str] = &[
        "apri", "aprimi", "chiudi", "cerca", "cercami", "trova", "trovami", "scrivi", "scrivimi", "manda", "mandami", "invia", "leggi", "leggimi",
        "metti", "mettimi", "vai", "torna", "clicca", "premi", "scorri", "dimmi", "fammi", "mostrami", "crea", "creami", "prepara", "preparami",
        "copia", "incolla", "salva", "sposta", "elimina", "cancella", "aggiungi", "riassumi", "riassumimi", "traduci", "avvia", "passa", "rispondi",
    ];
    let all = words(raw).join(" ");
    let text = without_courtesies(&all);
    text.split(' ').next().is_some_and(|first| VERBS.contains(&first)) || command(raw).is_some()
}

/// Letters and figures only, for comparing what was heard with what is written on the screen.
pub fn plain(text: &str) -> String {
    fold(text).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// How much two names are alike, from 0 to 1. "Figlio Bertolini" is how a microphone writes
/// "Filo Bertolini".
pub fn likeness(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=a.len()).collect();
    for (i, y) in b.iter().enumerate() {
        let mut diagonal = std::mem::replace(&mut row[0], i + 1);
        for (j, x) in a.iter().enumerate() {
            let best = (diagonal + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            diagonal = std::mem::replace(&mut row[j + 1], best);
        }
    }
    1.0 - row[a.len()] as f32 / a.len().max(b.len()).max(1) as f32
}

/// The last word usually has another one after it, even when the sentence could end there: "vai su".
pub fn ends_open(raw: &str) -> bool {
    words(raw).last().is_some_and(|last| OPEN_ENDED.contains(&last.as_str()))
}

/// Whether the speaker stopped in the middle: "Fammi il riassunto della…"
pub fn is_unfinished(raw: &str) -> bool {
    let trimmed = raw.trim_end();
    if trimmed.ends_with(',') || trimmed.ends_with("...") || trimmed.ends_with('…') {
        return true;
    }
    let words = words(raw);
    let Some(last) = words.last().filter(|_| !is_answer(raw)) else { return false };
    // "Vai su" and "scorri in giù" are complete.
    OPEN_ENDED.contains(&last.as_str()) && command(raw).is_none_or(|c| c.starts_with("open ") || c.starts_with("click ") || c.starts_with("go back to"))
}

/// Whether the user wants to know something. The rest is work to do.
pub fn is_question(raw: &str) -> bool {
    let all = words(raw).join(" ");
    let text = without_courtesies(&all);
    if command(raw).is_some() {
        return false;
    }
    raw.trim_end().ends_with('?')
        || strip(text, &[
            "che", "chi", "cosa", "come", "quando", "quanto", "quanta", "quanti", "quante", "quale", "quali", "dove", "perche", "cose", "chie", "dove", "qual",
            "dimmi", "spiegami", "sai", "secondo te", "raccontami", "ti ricordi", "ricordi", "riassumi", "riassumimi", "fammi un riassunto", "fammi il riassunto", "leggimi", "leggi",
        ]).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_heard_from_the_user_become_commands() {
        for (italian, english) in [
            ("Aprimi Whatsapp.", "open whatsapp"),
            ("Ok, ok, ok, allora aprimi aprimi YouTube.", "open youtube"),
            ("Voglio che mi apri Whatsapp.", "open whatsapp"),
            ("Ultron, mi apri WhatsApp per favore?", "open whatsapp"),
            ("Puoi aprire l'app Note?", "open note"),
            ("Vorrei che tu mi aprissi Spotify", ""),
            ("Apri l'applicazione Calendario", "open calendario"),
            ("Vai su Gmail", "open gmail"),
            ("Vai sulla scrivania", "open desktop"),
            ("Vai su repubblica.it", "open repubblica.it"),
            ("Portami su LinkedIn", "open linkedin"),
            ("Apri il sito di Repubblica", "open repubblica"),
            ("Apri i download", "open downloads"),
            ("Torna su WhatsApp", "go back to whatsapp"),
            ("Torna indietro", "go back"),
            ("Ok, no, no, adesso aprimi la chat con papà?", "open chat papa"),
            ("Apri la chat di Filo Bertolini", "open chat filo bertolini"),
            ("Aprimi il gruppo Famiglia", "open chat famiglia"),
            ("Clicca su Aggiornamenti", "click aggiornamenti"),
            ("Premi il pulsante Avanti", "click avanti"),
            ("Scorri in giù", "scroll down"),
            ("Vai un po' più giù", "scroll down a bit"),
            ("Scorri un po' più giù.", "scroll down a bit"),
            ("Vai su", "scroll up"),
            ("Vai in cima alla pagina", "scroll to the top"),
            ("Chiudi questa scheda", "close tab"),
            ("Metti in pausa", "pause"),
            ("Alza il volume", "volume up"),
            ("Cerca voli per Milano su Google", "search google for voli per milano"),
            ("Cerca su YouTube la partita della Roma", "search youtube for la partita della roma"),
            ("Metti Battisti su YouTube", "play battisti on youtube"),
        ] {
            assert_eq!(command(italian).as_deref().unwrap_or_default(), english, "{italian}");
        }
    }

    #[test]
    fn what_needs_a_model_is_left_to_it() {
        for text in [
            "", "Ok", "Ultron", "Apri WhatsApp e scrivi a papà", "Apri l'ultimo video", "Fammi il riassunto della chat", "Come apro WhatsApp?",
            "Cerca il file di ieri", "Scrivi una mail a Marco", "Mamma mi ha chiesto di aprire la porta", "Apri la prima mail", "Non aprire WhatsApp",
            "Clicca su quello rosso", "Manda un messaggio a papà", "Metti la sveglia alle sette",
            "Torna a lavorare sul documento", "Apri il documento che ho scaricato ieri e mandalo a Marco",
        ] {
            assert_eq!(command(text), None, "{text}");
        }
    }

    #[test]
    fn a_sentence_that_stops_halfway_is_not_over() {
        for text in ["Fammi il riassunto della", "Che cosa mi", "Aprimi", "Apri la chat con", "Vai sulla", "Avrei mi lasciato...", "Allora,", "Cercami un", "Scrivi a papà che"] {
            assert!(is_unfinished(text), "{text}");
        }
        for text in ["Fammi il riassunto", "Vai su", "Scorri giù", "Aprimi WhatsApp", "Che ore sono?", "Sì.", "No, no.", "Ok", "Torna indietro", "Apri la chat con papà", ""] {
            assert!(!is_unfinished(text), "{text}");
        }
    }

    #[test]
    fn questions_are_told_from_work() {
        for text in ["Che ore sono?", "Ultron, mi senti?", "Quanto fa sette per otto", "Allora, dimmi cosa vedi", "Fammi il riassunto della chat"] {
            assert!(is_question(text), "{text}");
        }
        for text in ["Aprimi WhatsApp", "Mi apri WhatsApp?", "Scrivi a papà che arrivo", "Prepara una mail per Marco"] {
            assert!(!is_question(text), "{text}");
        }
    }
}
