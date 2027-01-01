//! The assistant's Italian voice: Fish Audio S3 Pro, played so that a stop silences it at once.
//!
//! A Mac plays MP3 with `afplay`. Elsewhere the phrases come as WAV and `output` plays them. The voice is
//! one of Fish Audio or a recording on this computer: see `samples`.
use crate::output::{self, Output, Sound};
use crate::samples::{SampleVoice, VoiceChoice, load_sample_voice};
use crate::speech_out::{SpeechFeedbackGuard, StopSpeech};
#[cfg(unix)]
use anyhow::Context;
use anyhow::{anyhow, bail, Result};
use buadive_core::{AppConfig, VoiceProfile, FISH_MODEL_DRAMA, FISH_MODEL_FREE};
use parking_lot::Mutex;
use reqwest::header::{HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;
#[cfg(unix)]
use std::{fs::File, io, process::{Child, Command, Stdio}};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};
use tokio::sync::watch;

pub const FISH_TTS_ENDPOINT: &str = "https://api.fish.audio/v1/tts";
/// Order code, address, time and amount: what a voice usually reads wrong.
pub const HARD_ITALIAN_SAMPLE: &str =
    "Ordine QX-7140 in consegna a Via S. Pietro 45 alle 14:30, totale 1.249,99 euro.";

/// The phrases still take their time and show on screen, without a sound.
pub static MUTA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How often to check whether the player has finished. A stop does not wait for this.
const POLL: Duration = Duration::from_millis(15);

/// What the player of this system takes, and how many bytes of it make a millisecond: 128 kbps, or
/// 44.1 kHz with 16 bits.
const FORMAT: &str = if cfg!(target_os = "macos") { "mp3" } else { "wav" };
const BYTES_PER_MS: u64 = if cfg!(target_os = "macos") { 16 } else { 88 };

/// What the voice has used since the app started. Requests stopped halfway are not counted.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FishUsageStats {
    /// Successful requests. All the other figures are about these.
    pub requests: u64,
    pub failed_requests: u64,
    /// UTF-8 bytes sent in `text`, which is what Fish Audio bills.
    pub bytes_in: u64,
    pub audio_bytes: u64,
    pub last_ttfa_ms: Option<u64>,
    /// Until the whole phrase had arrived, which is when it starts to play.
    pub last_ready_ms: Option<u64>,
    /// Why the latest phrase was not heard. Empty again after one that works.
    pub last_error: Option<String>,
    pub estimated_usd: f64,
    pub last_model: String,
    pub last_profile: VoiceProfile,
}

/// One spoken text, as MP3 on a Mac and as WAV elsewhere.
#[derive(Debug, Clone)]
pub struct FishClip {
    pub audio: Vec<u8>,
    /// From sending the request to the first byte of audio.
    pub ttfa_ms: u64,
    pub total_ms: u64,
    pub bytes_in: u64,
    pub estimated_usd: f64,
    pub model: &'static str,
    pub profile: VoiceProfile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeakOutcome {
    /// Played to the end.
    Finished,
    /// Stopped by the user.
    Interrupted,
    /// Replaced by a newer phrase.
    Superseded,
    /// The voice is off in the settings.
    Disabled,
}

/// List price in dollars. Fish Audio bills every id it does not know as `s3-pro`.
pub fn estimated_usd(model: &str, utf8_bytes: u64) -> f64 {
    let per_million = match model {
        FISH_MODEL_FREE => 0.0,
        FISH_MODEL_DRAMA => 50.0,
        _ => 15.0,
    };
    utf8_bytes as f64 / 1_000_000.0 * per_million
}

/// An ID3 tag or a valid MPEG Layer III frame header.
pub fn is_mp3(bytes: &[u8]) -> bool {
    match *bytes {
        [b'I', b'D', b'3', major, ..] => major != 0xFF && bytes.len() >= 10,
        [0xFF, b, c, _, ..] => {
            let (sync, version, layer) = (b >> 5, b >> 3 & 3, b >> 1 & 3);
            let (bitrate, sample_rate) = (c >> 4, c >> 2 & 3);
            sync == 7 && version != 1 && layer == 1 && (1..15).contains(&bitrate) && sample_rate != 3
        }
        _ => false,
    }
}

/// The sound asked for and not, say, an error sent as if all went well.
fn is_audio(bytes: &[u8]) -> bool {
    if FORMAT == "mp3" { is_mp3(bytes) } else { output::is_wav(bytes) }
}

#[derive(Serialize)]
struct TtsBody<'a> {
    text: Cow<'a, str>,
    format: &'static str,
    latency: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    reference_id: Option<&'a str>,
}

/// A checked request. Making one costs nothing and reports what the user has to fix.
struct SpeechRequest<'a> {
    body: TtsBody<'a>,
    /// The recording to speak like, in place of a voice of Fish Audio.
    sample: Option<Arc<SampleVoice>>,
    model: &'static str,
    profile: VoiceProfile,
    key: String,
    authorization: HeaderValue,
}

impl<'a> SpeechRequest<'a> {
    fn new(cfg: &'a AppConfig, profile: VoiceProfile, text: &'a str) -> Result<Self> {
        let key = cfg
            .fish_key()
            .ok_or_else(|| anyhow!("Manca la chiave Fish Audio. Scrivila nel file .env."))?;
        let mut authorization =
            HeaderValue::from_str(&format!("Bearer {key}")).map_err(|_| anyhow!(INVALID_KEY))?;
        authorization.set_sensitive(true);
        let text = without_links(text.trim());
        if !has_words(&text) {
            bail!(NOTHING_TO_READ);
        }
        let model = cfg.fish_model_id();
        // Far beyond any spoken reply, about an hour of speech, so there is nothing to split.
        let limit = if model == FISH_MODEL_FREE { 65_536 } else { 262_144 };
        if text.len() > limit {
            bail!("Testo troppo lungo da leggere: {} KB su un massimo di {} KB.", text.len().div_ceil(1024), limit / 1024);
        }
        let chosen = cfg.fish_voice_id(profile);
        let (reference_id, sample) = match VoiceChoice::parse(chosen.unwrap_or_default())? {
            VoiceChoice::Sample(name) => (None, Some(load_sample_voice(&cfg.voice_samples_dir, &name)?)),
            _ => (chosen, None),
        };
        Ok(Self {
            // A phrase is played once it has all arrived, and then "normal", the best quality, takes as long as "low".
            body: TtsBody { text, format: FORMAT, latency: "normal", reference_id },
            sample,
            model,
            profile,
            key,
            authorization,
        })
    }

    /// The same words in the same voice, whatever the key.
    fn id(&self) -> u64 {
        let voice = match &self.sample {
            Some(sample) => Cow::Owned(format!("{:016x}", sample.id)),
            None => Cow::Borrowed(self.body.reference_id.unwrap_or_default()),
        };
        buadive_core::fnv1a_64(format!("{}\n{voice}\n{}", self.model, self.body.text).as_bytes())
    }

    fn bytes_in(&self) -> u64 {
        self.body.text.len() as u64
    }

    /// How long the server may be silent. The free model answers after a queue that can last most of
    /// a minute, s3-pro in less than a second.
    fn patience(&self) -> Duration {
        Duration::from_secs(if self.model == FISH_MODEL_FREE { 75 } else { 20 })
    }

    async fn within<T>(&self, answer: impl Future<Output = reqwest::Result<T>>) -> Result<T> {
        match tokio::time::timeout(self.patience(), answer).await {
            Ok(answer) => answer.map_err(network_error),
            Err(_) if self.model == FISH_MODEL_FREE => bail!(FREE_QUEUE),
            Err(_) => bail!(NO_ANSWER),
        }
    }

    fn rejection(&self, status: u16, body: &[u8]) -> String {
        #[derive(Deserialize)]
        struct Rejection {
            message: String,
        }
        let message = serde_json::from_slice::<Rejection>(body).map(|r| r.message).unwrap_or_default();
        let message: String = message.replace(&self.key, "***").chars().take(200).collect();
        match status {
            400 if message.contains("no speakable content") => NOTHING_TO_READ.into(),
            400 if message.contains("Reference Audio") => format!(
                "Fish Audio non riesce a usare il campione della voce {}. Rifallo in mp3, con 10-30 secondi di parlato.",
                self.sample.as_ref().map_or(self.profile.label(), |sample| &sample.name)
            ),
            400 if message.contains("Reference not found") => format!(
                "Fish Audio non trova la voce {}. Scegline una da «Scegli la voce».",
                self.profile.label()
            ),
            401 => INVALID_KEY.into(),
            402 => "Credito Fish Audio assente. Ricarica il conto o scegli il modello s3-pro-free.".into(),
            429 => "Troppe richieste a Fish Audio. Riprova fra qualche secondo.".into(),
            500..=599 => format!("Fish Audio non è disponibile in questo momento ({status}). Riprova fra poco."),
            _ if message.is_empty() => format!("Fish Audio ha rifiutato la richiesta ({status})."),
            _ => format!("Fish Audio ha rifiutato la richiesta ({status}): {message}"),
        }
    }
}

const INVALID_KEY: &str = "Chiave Fish Audio non valida. Controllala nel file .env.";
const NO_ANSWER: &str = "Fish Audio non ha risposto in tempo. Riprova.";
const FREE_QUEUE: &str = "Il modello gratuito di Fish Audio è in coda e non ha risposto. Riprova o scegli s3-pro.";
const NOTHING_TO_READ: &str = "Il testo non contiene parole da leggere.";

/// S3 Pro takes `[...]` as a direction for the delivery and does not read it, so a note link such as
/// `[[Rossi|il cliente]]` or `[listino](listino.md)` would go missing. Keeps the visible words and
/// leaves out images, as S3 Pro does.
fn without_links(text: &str) -> Cow<'_, str> {
    if !text.contains("[[") && !text.contains("](") {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        let link = if let Some(inner) = rest.strip_prefix("[[") {
            inner.split_once("]]").map(|(name, after)| (name.rsplit('|').next().unwrap_or(name), after))
        } else {
            rest[1..].split_once(']').and_then(|(name, after)| {
                Some((name, after.strip_prefix('(')?.split_once(')')?.1))
            })
        };
        rest = match link {
            Some((_, after)) if out.ends_with('!') => {
                out.pop();
                after
            }
            Some((name, after)) => {
                out.push_str(name);
                after
            }
            None => {
                out.push('[');
                &rest[1..]
            }
        };
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// False for punctuation and `[directions]` alone, which Fish Audio refuses.
fn has_words(text: &str) -> bool {
    let mut directions = 0usize;
    text.chars().any(|c| {
        match c {
            '[' => directions += 1,
            ']' => directions = directions.saturating_sub(1),
            _ => {}
        }
        directions == 0 && c.is_alphanumeric()
    })
}

/// Where a voice can take a breath. The first piece is short, because nothing is heard until it has
/// arrived. The next ones arrive while the one before is playing.
pub fn pieces(text: &str) -> Vec<&str> {
    sentences(text).into_iter().enumerate().flat_map(|(at, sentence)| breaths(sentence, at == 0)).collect()
}

/// A sentence of 160 characters takes six seconds to arrive: a long one is also cut at a pause it already
/// has. The first one is waited for in silence, so it is cut sooner.
fn breaths(sentence: &str, first: bool) -> Vec<&str> {
    let mut breaths = Vec::new();
    let mut rest = sentence;
    loop {
        let (long, least) = if first && breaths.is_empty() { (70, 24) } else { (120, 40) };
        let pause = |marks: &[char]| rest.match_indices(marks).map(|(at, mark)| at + mark.len()).find(|&at| {
            rest[at..].starts_with(char::is_whitespace) && rest[..at].chars().count() >= least && rest[at..].chars().count() >= least
        });
        if rest.chars().count() <= long {
            break;
        }
        let Some(at) = pause(&[';', ':']).filter(|&at| rest[..at].chars().count() <= long).or_else(|| pause(&[',', ';', ':'])) else { break };
        breaths.push(rest[..at].trim());
        rest = rest[at..].trim();
    }
    breaths.push(rest);
    breaths
}

fn sentences(text: &str) -> Vec<&str> {
    const FIRST: usize = 12;
    const NEXT: usize = 90;
    let mut pieces = Vec::new();
    let mut from = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let ends = matches!(c, '.' | '!' | '?' | '…' | '\n') && chars.peek().is_some_and(|(_, next)| next.is_whitespace());
        let end = at + c.len_utf8();
        let enough = if pieces.is_empty() { FIRST } else { NEXT };
        // "S. Pietro", "Dott. Rossi" and "n. 5" go on.
        let word = text[from..at].rsplit(char::is_whitespace).next().unwrap_or_default();
        let shortened = c == '.' && (word.chars().count() <= 2 || matches!(word.to_lowercase().as_str(), "dott" | "sig" | "ing" | "avv" | "prof" | "arch" | "geom" | "spett" | "pag" | "art" | "tel" | "ecc"));
        if ends && !shortened && end - from >= enough && has_words(&text[from..end]) && has_words(&text[end..]) {
            pieces.push(text[from..end].trim());
            from = end;
        }
    }
    pieces.push(text[from..].trim());
    pieces
}

fn network_error(e: reqwest::Error) -> anyhow::Error {
    let message = if e.is_timeout() {
        NO_ANSWER
    } else if e.is_connect() {
        "Fish Audio non è raggiungibile. Controlla la connessione."
    } else {
        "Il collegamento con Fish Audio si è interrotto. Riprova."
    };
    anyhow::Error::new(e.without_url()).context(message)
}

/// What makes the sound. `Program` takes the audio file as standard input.
enum Player {
    #[cfg(unix)]
    Program { program: &'static str, args: &'static [&'static str] },
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Line(Output),
    /// Goes on for this long, whatever it is given, and then fails if it has a reason.
    #[cfg(all(test, not(unix)))]
    Scripted(Duration, Option<&'static str>),
}

/// How loud the voice is, from 10 to 100, apart from the volume of the computer.
static LOUDNESS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(100);

/// Raises or lowers the voice from the next phrase on, and gives the new value.
pub fn change_loudness(by: i32) -> u32 {
    let next = LOUDNESS.load(std::sync::atomic::Ordering::Relaxed).saturating_add_signed(by).clamp(10, 100);
    LOUDNESS.store(next, std::sync::atomic::Ordering::Relaxed);
    next
}

/// ULTRON_MUTO plays every phrase in real time without a sound, for tests at night.
fn is_muted() -> bool {
    MUTA.load(std::sync::atomic::Ordering::SeqCst) || std::env::var_os("ULTRON_MUTO").is_some()
}

fn system_player() -> Player {
    #[cfg(target_os = "macos")]
    return Player::Program { program: "/usr/bin/afplay", args: &["/dev/stdin"] };
    #[cfg(not(target_os = "macos"))]
    Player::Line(Output::default())
}

impl Player {
    fn start(&self, audio: &[u8]) -> Result<Playback> {
        let loudness = if is_muted() { 0. } else { f64::from(LOUDNESS.load(std::sync::atomic::Ordering::Relaxed)) / 100. };
        match self {
            #[cfg(unix)]
            Self::Program { program, args } => {
                let clip = unnamed_file(audio).context("Impossibile preparare l'audio da riprodurre.")?;
                let quieter = (loudness < 1. && args.contains(&"/dev/stdin")).then(|| format!("{loudness:.2}"));
                Command::new(program)
                    .args(quieter.iter().flat_map(|v| ["-v", v.as_str()]))
                    .args(*args)
                    // The API key may be in our environment.
                    .env_clear()
                    .stdin(clip)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map(Playback::Program)
                    .context("Impossibile avviare la riproduzione audio.")
            }
            Self::Line(_) if loudness == 0. => Output::silent(audio).map(Playback::Line),
            Self::Line(output) => output.start(audio, loudness as f32).map(Playback::Line),
            #[cfg(all(test, not(unix)))]
            Self::Scripted(length, failure) => Ok(Playback::Scripted(Instant::now() + *length, *failure, Arc::default())),
        }
    }
}

/// A phrase that is being heard.
enum Playback {
    #[cfg(unix)]
    Program(Child),
    Line(Sound),
    #[cfg(all(test, not(unix)))]
    Scripted(Instant, Option<&'static str>, Arc<std::sync::atomic::AtomicBool>),
}

impl Playback {
    /// Ends the sound within a few milliseconds. A program is gone when this returns.
    fn stop(&mut self) {
        match self {
            #[cfg(unix)]
            Self::Program(player) => {
                let _ = player.kill();
                let _ = player.wait();
            }
            Self::Line(sound) => sound.stop(),
            #[cfg(all(test, not(unix)))]
            Self::Scripted(_, _, stopped) => stopped.store(true, std::sync::atomic::Ordering::SeqCst),
        }
    }

    /// `None` while it goes on, then how it ended.
    fn finished(&mut self) -> Option<Result<()>> {
        match self {
            #[cfg(unix)]
            Self::Program(player) => match player.try_wait() {
                Ok(None) => None,
                Ok(Some(status)) if status.success() => Some(Ok(())),
                Ok(Some(status)) => Some(Err(anyhow!("Riproduzione audio non riuscita ({status})."))),
                Err(error) => Some(Err(anyhow::Error::new(error).context("Riproduzione audio non riuscita."))),
            },
            Self::Line(sound) => sound.finished(),
            #[cfg(all(test, not(unix)))]
            Self::Scripted(end, failure, _) => (Instant::now() >= *end).then(|| match failure {
                Some(failure) => Err(anyhow!("Riproduzione audio non riuscita ({failure}).")),
                None => Ok(()),
            }),
        }
    }
}

/// A private file that loses its name before the audio goes in, so that nothing is ever left
/// behind, even after a crash.
#[cfg(unix)]
fn unnamed_file(audio: &[u8]) -> io::Result<File> {
    use std::io::{Seek, Write};
    use std::os::unix::fs::OpenOptionsExt;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = format!("buadive-voice-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let path = std::env::temp_dir().join(name);
    let mut file = File::options().read(true).write(true).create_new(true).mode(0o600).open(&path)?;
    std::fs::remove_file(&path)?;
    file.write_all(audio)?;
    file.rewind()?;
    Ok(file)
}

/// The phrase being synthesized or played. Whoever takes it out of `Turns` decides how it ends.
struct Current {
    id: u64,
    end: watch::Sender<Option<SpeakOutcome>>,
    playing: Option<Playing>,
}

struct Playing {
    player: Playback,
    /// Id of this voice in the guard.
    voice: u64,
}

#[derive(Default)]
struct Turns {
    /// Generation number, so that a phrase that is over cannot touch the one after it.
    last: u64,
    current: Option<Current>,
}

struct Inner {
    http: Result<reqwest::Client, String>,
    endpoint: String,
    player: Player,
    guard: SpeechFeedbackGuard,
    stats: Mutex<FishUsageStats>,
    turns: Mutex<Turns>,
    /// Phrases that are always the same, ready to play at once.
    ready: Mutex<HashMap<u64, Arc<FishClip>>>,
}

impl Inner {
    fn begin(self: &Arc<Self>) -> Turn {
        let (end, ended) = watch::channel(None);
        let mut turns = self.turns.lock();
        if let Some(old) = turns.current.take() {
            self.end(old, SpeakOutcome::Superseded);
        }
        turns.last += 1;
        let id = turns.last;
        turns.current = Some(Current { id, end, playing: None });
        Turn { inner: Arc::clone(self), id, ended }
    }

    /// The sound is over when this returns, a few milliseconds after the call.
    fn end(&self, current: Current, outcome: SpeakOutcome) {
        if let Some(Playing { mut player, voice }) = current.playing {
            player.stop();
            self.guard.end_voice(voice);
        }
        current.end.send_replace(Some(outcome));
    }
}

impl StopSpeech for Inner {
    fn stop_speech(&self) -> bool {
        let mut turns = self.turns.lock();
        let current = turns.current.take();
        let active = current.is_some();
        if let Some(current) = current {
            self.end(current, SpeakOutcome::Interrupted);
        }
        active
    }
}

/// One phrase, from the request to the end of the sound. Dropping it silences it.
struct Turn {
    inner: Arc<Inner>,
    id: u64,
    ended: watch::Receiver<Option<SpeakOutcome>>,
}

impl Turn {
    /// Resolves when a stop or a newer phrase ends this one.
    async fn ended(&mut self) -> SpeakOutcome {
        self.ended.wait_for(Option::is_some).await.ok().and_then(|end| *end).unwrap_or(SpeakOutcome::Interrupted)
    }

    /// Plays one piece of the phrase. The phrase is over after the `last` one.
    async fn play(&mut self, audio: &[u8], spoken: &str, last: bool) -> Result<SpeakOutcome> {
        let player = self.inner.player.start(audio)?;
        if !self.hold(player, spoken) {
            return Ok(self.ended().await);
        }
        // Twice the length, plus the start: a player that hangs must not
        // leave the microphone waiting for the end of our voice.
        let limit = Duration::from_millis(audio.len() as u64 * 2 / BYTES_PER_MS) + Duration::from_secs(10);
        let started = Instant::now();
        loop {
            tokio::select! {
                biased;
                outcome = self.ended() => return Ok(outcome),
                () = tokio::time::sleep(POLL) => {}
            }
            match self.finished(last) {
                None if started.elapsed() > limit => bail!("La riproduzione audio si è bloccata."),
                None => {}
                Some(end) => return end.map(|()| SpeakOutcome::Finished),
            }
        }
    }

    /// False when this phrase ended while the player was starting. The player is then gone already.
    fn hold(&self, mut player: Playback, spoken: &str) -> bool {
        let mut turns = self.inner.turns.lock();
        if let Some(current) = turns.current.as_mut().filter(|c| c.id == self.id) {
            current.playing = Some(Playing { player, voice: self.inner.guard.begin_voice(spoken) });
            return true;
        }
        drop(turns);
        player.stop();
        false
    }

    /// How the sound ended by itself, once.
    fn finished(&self, last: bool) -> Option<Result<()>> {
        let mut turns = self.inner.turns.lock();
        let current = turns.current.as_mut().filter(|c| c.id == self.id)?;
        let end = current.playing.as_mut()?.player.finished()?;
        if !last && end.is_ok() {
            if let Some(Playing { voice, .. }) = current.playing.take() {
                self.inner.guard.end_voice(voice);
            }
        } else if let Some(current) = turns.current.take() {
            self.inner.end(current, SpeakOutcome::Finished);
        }
        Some(end)
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut turns = self.inner.turns.lock();
        if let Some(current) = turns.current.take_if(|c| c.id == self.id) {
            self.inner.end(current, SpeakOutcome::Interrupted);
        }
    }
}

/// Speaks with Fish Audio S3 Pro, one phrase at a time. Clones share the connection, the figures
/// and the phrase in progress.
#[derive(Clone)]
pub struct FishSpeaker {
    inner: Arc<Inner>,
}

impl FishSpeaker {
    /// `guard.cancel_on_barge_in()` silences this voice from now on.
    pub fn new(guard: SpeechFeedbackGuard) -> Self {
        // Solo nel laboratorio: al posto di Fish Audio risponde un server di prova su questa macchina.
        if let Ok(finto) = std::env::var("ULTRON_FISH_DI_PROVA") {
            return Self::with(guard, &finto, false, system_player());
        }
        Self::with(guard, FISH_TTS_ENDPOINT, true, system_player())
    }

    fn with(guard: SpeechFeedbackGuard, endpoint: &str, https_only: bool, player: Player) -> Self {
        let http = reqwest::Client::builder()
            .https_only(https_only)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(180))
            // A new connection costs a few round trips before the first sound.
            .pool_idle_timeout(Duration::from_secs(300))
            .tcp_keepalive(Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string());
        let inner = Arc::new(Inner {
            http,
            endpoint: endpoint.to_owned(),
            player,
            guard,
            stats: Mutex::default(),
            turns: Mutex::default(),
            ready: Mutex::default(),
        });
        let voice: Weak<Inner> = Arc::downgrade(&inner);
        inner.guard.add_voice(voice);
        Self { inner }
    }

    /// Audio of `text`, without playing it. `stop` does not reach this: use `speak_as` for speech
    /// that a stop must silence before it starts.
    pub async fn synthesize(&self, cfg: &AppConfig, profile: VoiceProfile, text: &str) -> Result<FishClip> {
        self.fetch(&SpeechRequest::new(cfg, profile, text)?).await
    }

    /// Reads `text` with the active voice of `cfg`. A new phrase replaces the one in progress.
    /// Returns when the sound is over.
    pub async fn speak(&self, cfg: &AppConfig, text: &str) -> Result<SpeakOutcome> {
        self.speak_as(cfg, cfg.active_voice_profile, text).await
    }

    pub async fn speak_as(&self, cfg: &AppConfig, profile: VoiceProfile, text: &str) -> Result<SpeakOutcome> {
        if !cfg.fish_tts_enabled {
            self.inner.stats.lock().last_error = None;
            return Ok(SpeakOutcome::Disabled);
        }
        let outcome = self.read_aloud(cfg, profile, text).await;
        if let Err(error) = &outcome {
            // A missing key and a player that fails leave the user in silence too.
            self.inner.stats.lock().last_error = Some(error.to_string());
        }
        outcome
    }

    async fn read_aloud(&self, cfg: &AppConfig, profile: VoiceProfile, text: &str) -> Result<SpeakOutcome> {
        // Before silencing the phrase in progress.
        let whole = SpeechRequest::new(cfg, profile, text)?;
        let ready = self.inner.ready.lock().get(&whole.id()).cloned();
        let mut turn = self.inner.begin();
        if let Some(clip) = ready {
            return turn.play(&clip.audio, &whole.body.text, true).await;
        }
        let requests = pieces(&whole.body.text).into_iter()
            .map(|piece| SpeechRequest::new(cfg, profile, piece)).collect::<Result<Vec<_>>>()?;
        type Arriving<'a> = std::pin::Pin<Box<dyn Future<Output = Result<FishClip>> + Send + 'a>>;
        let mut arriving: Option<Arriving<'_>> = Some(Box::pin(self.fetch(&requests[0])));
        for (at, request) in requests.iter().enumerate() {
            let last = at + 1 == requests.len();
            let Some(mut this) = arriving.take() else { break };
            let clip = tokio::select! {
                biased;
                outcome = turn.ended() => return Ok(outcome),
                clip = &mut this => clip?,
            };
            if last {
                return turn.play(&clip.audio, &request.body.text, true).await;
            }
            // The next piece arrives while this one is heard.
            let mut next: Arriving<'_> = Box::pin(self.fetch(&requests[at + 1]));
            let playing = turn.play(&clip.audio, &request.body.text, false);
            tokio::pin!(playing);
            let mut early = None;
            let outcome = loop {
                tokio::select! {
                    biased;
                    outcome = &mut playing => break outcome?,
                    clip = &mut next, if early.is_none() => early = Some(clip),
                }
            };
            if outcome != SpeakOutcome::Finished {
                return Ok(outcome);
            }
            arriving = Some(match early {
                Some(clip) => Box::pin(std::future::ready(clip)),
                None => next,
            });
        }
        Ok(SpeakOutcome::Finished)
    }

    /// Gets phrases that are always the same, so that they play at once. They stay in `folder`, one
    /// file each, and are paid for only the first time. Never for words that come from the user.
    pub async fn prepare(&self, cfg: &AppConfig, profile: VoiceProfile, texts: &[&str], folder: Option<&Path>) -> Result<()> {
        for text in texts {
            let request = SpeechRequest::new(cfg, profile, text)?;
            let id = request.id();
            if self.inner.ready.lock().contains_key(&id) {
                continue;
            }
            let file = folder.map(|folder| folder.join(format!("{id:016x}-{}.{FORMAT}", request.body.latency)));
            let kept = file.as_deref().and_then(|file| std::fs::read(file).ok()).filter(|audio| is_audio(audio));
            let clip = match kept {
                Some(audio) => FishClip {
                    audio, ttfa_ms: 0, total_ms: 0, bytes_in: 0, estimated_usd: 0.0, model: request.model, profile,
                },
                None => {
                    let clip = self.fetch(&request).await?;
                    if let Some(file) = &file
                        && let Err(error) = std::fs::create_dir_all(file.parent().unwrap_or(Path::new("."))).and_then(|()| std::fs::write(file, &clip.audio))
                    {
                        tracing::debug!("A phrase stays in memory only: {error}");
                    }
                    clip
                }
            };
            self.inner.ready.lock().insert(id, Arc::new(clip));
        }
        Ok(())
    }

    /// Drops the audio of a phrase that will not be said again.
    pub fn forget(&self, cfg: &AppConfig, profile: VoiceProfile, text: &str) {
        if let Ok(request) = SpeechRequest::new(cfg, profile, text) {
            self.inner.ready.lock().remove(&request.id());
        }
    }

    /// Whether `text` can be heard without waiting.
    pub fn is_ready(&self, cfg: &AppConfig, text: &str) -> bool {
        SpeechRequest::new(cfg, cfg.active_voice_profile, text).is_ok_and(|request| self.inner.ready.lock().contains_key(&request.id()))
    }

    /// Plays a clip whose words are `spoken_text`. Replaces the phrase in progress.
    pub async fn play(&self, clip: &FishClip, spoken_text: &str) -> Result<SpeakOutcome> {
        self.inner.begin().play(&clip.audio, spoken_text, true).await
    }

    /// Silences the voice before returning. Also drops a phrase that is still being synthesized.
    /// True when there was one.
    pub fn stop(&self) -> bool {
        self.inner.stop_speech()
    }

    /// True while sound is playing, not yet during the synthesis.
    pub fn is_speaking(&self) -> bool {
        self.inner.turns.lock().current.as_ref().is_some_and(|c| c.playing.is_some())
    }

    pub fn stats(&self) -> FishUsageStats {
        self.inner.stats.lock().clone()
    }

    async fn fetch(&self, request: &SpeechRequest<'_>) -> Result<FishClip> {
        let clip = self.download(request).await;
        let mut stats = self.inner.stats.lock();
        match &clip {
            Ok(clip) => {
                stats.requests += 1;
                stats.bytes_in += clip.bytes_in;
                stats.audio_bytes += clip.audio.len() as u64;
                stats.last_ttfa_ms = Some(clip.ttfa_ms);
                stats.last_ready_ms = Some(clip.total_ms);
                stats.last_error = None;
                stats.estimated_usd += clip.estimated_usd;
                stats.last_model = clip.model.to_owned();
                stats.last_profile = clip.profile;
            }
            Err(error) => {
                stats.failed_requests += 1;
                stats.last_error = Some(error.to_string());
            }
        }
        clip
    }

    async fn download(&self, request: &SpeechRequest<'_>) -> Result<FishClip> {
        let http = self.inner.http.as_ref().map_err(|e| anyhow!("Impossibile preparare il collegamento sicuro: {e}"))?;
        let sent = Instant::now();
        let sending = http
            .post(&self.inner.endpoint)
            .header(AUTHORIZATION, &request.authorization)
            .header("model", request.model);
        let sending = match &request.sample {
            None => sending.json(&request.body),
            Some(sample) => {
                let TtsBody { text, format, latency, .. } = &request.body;
                sending.header(CONTENT_TYPE, "application/msgpack").body(sample.body(&[("text", text), ("format", format), ("latency", latency)]))
            }
        };
        let mut response = request.within(sending.send()).await?;
        let status = response.status();
        if !status.is_success() {
            let body = response.bytes().await.unwrap_or_default();
            return Err(anyhow!("HTTP {}", status.as_u16()).context(request.rejection(status.as_u16(), &body)));
        }
        let mut audio = Vec::new();
        let mut first = None;
        while let Some(chunk) = request.within(response.chunk()).await? {
            if !chunk.is_empty() {
                first.get_or_insert_with(|| sent.elapsed());
                audio.extend_from_slice(&chunk);
            }
        }
        let Some(first) = first.filter(|_| is_audio(&audio)) else {
            bail!("Fish Audio non ha restituito un audio valido. Riprova.");
        };
        Ok(FishClip {
            audio,
            ttfa_ms: first.as_millis() as u64,
            total_ms: sent.elapsed().as_millis() as u64,
            bytes_in: request.bytes_in(),
            estimated_usd: estimated_usd(request.model, request.bytes_in()),
            model: request.model,
            profile: request.profile,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use buadive_core::FISH_MODEL_PRO;
    use crate::samples::tests::{Folder, unpack};
    use serde_json::{json, Value};
    use std::io;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    const KEY: &str = "test-key-0123456789";

    /// What the local server answers to one request.
    #[derive(Clone)]
    enum Reply {
        /// Audio in two chunks, the second one after this many milliseconds.
        Audio(Vec<u8>, u64),
        Error(u16, &'static str),
        /// Takes the request and never answers.
        Silence,
        /// Sends the start of the audio and never the rest.
        HalfAudio,
        /// Closes the connection in the middle of the audio.
        Cut,
    }

    struct Request {
        head: String,
        body: Value,
    }

    impl Request {
        fn header(&self, name: &str) -> Option<&str> {
            self.head.lines().filter_map(|l| l.split_once(": ")).find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v)
        }
    }

    /// Speaks just enough of the Fish Audio protocol over plain HTTP on this machine.
    struct Server {
        endpoint: String,
        requests: Arc<Mutex<Vec<Request>>>,
        connections: Arc<AtomicUsize>,
    }

    impl Server {
        async fn start(replies: impl IntoIterator<Item = Reply>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = format!("http://{}/v1/tts", listener.local_addr().unwrap());
            let requests = Arc::new(Mutex::new(Vec::new()));
            let connections = Arc::new(AtomicUsize::new(0));
            let replies = Arc::new(Mutex::new(replies.into_iter().collect::<std::collections::VecDeque<_>>()));
            let (seen, opened) = (Arc::clone(&requests), Arc::clone(&connections));
            tokio::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    opened.fetch_add(1, Ordering::SeqCst);
                    tokio::spawn(answer(stream, Arc::clone(&replies), Arc::clone(&seen)));
                }
            });
            Self { endpoint, requests, connections }
        }

        async fn wait_for_requests(&self, count: usize) {
            until(|| self.requests.lock().len() >= count).await;
        }
    }

    async fn answer(
        mut stream: TcpStream,
        replies: Arc<Mutex<std::collections::VecDeque<Reply>>>,
        seen: Arc<Mutex<Vec<Request>>>,
    ) -> io::Result<()> {
        let mut data = Vec::new();
        loop {
            let head_end = loop {
                if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                    break at + 4;
                }
                if stream.read_buf(&mut data).await? == 0 {
                    return Ok(());
                }
            };
            let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
            let mut request = Request { head, body: Value::Null };
            let length: usize = request.header("content-length").unwrap().parse().unwrap();
            while data.len() < head_end + length {
                stream.read_buf(&mut data).await?;
            }
            let mut body = &data[head_end..head_end + length];
            request.body = match request.header("content-type") {
                Some("application/msgpack") => unpack(&mut body),
                _ => serde_json::from_slice(body).unwrap(),
            };
            data.drain(..head_end + length);
            seen.lock().push(request);

            let reply = replies.lock().pop_front().expect("more requests than replies");
            const AUDIO: &[u8] = b"HTTP/1.1 200 OK\r\ncontent-type: audio/mpeg\r\ntransfer-encoding: chunked\r\n\r\n";
            match reply {
                Reply::Audio(audio, pause) => {
                    stream.write_all(AUDIO).await?;
                    let (first, rest) = audio.split_at(audio.len() / 2);
                    write_chunk(&mut stream, first).await?;
                    tokio::time::sleep(Duration::from_millis(pause)).await;
                    write_chunk(&mut stream, rest).await?;
                    stream.write_all(b"0\r\n\r\n").await?;
                }
                Reply::Error(status, message) => {
                    let body = json!({ "status": status, "message": message }).to_string();
                    let head = format!("HTTP/1.1 {status} Error\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n", body.len());
                    stream.write_all((head + &body).as_bytes()).await?;
                }
                Reply::Silence => std::future::pending().await,
                Reply::HalfAudio => {
                    stream.write_all(AUDIO).await?;
                    write_chunk(&mut stream, &silence(1)).await?;
                    std::future::pending().await
                }
                Reply::Cut => {
                    stream.write_all(AUDIO).await?;
                    write_chunk(&mut stream, &silence(1)).await?;
                    return Ok(());
                }
            }
        }
    }

    async fn write_chunk(stream: &mut TcpStream, data: &[u8]) -> io::Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        stream.write_all(format!("{:x}\r\n", data.len()).as_bytes()).await?;
        stream.write_all(data).await?;
        stream.write_all(b"\r\n").await?;
        stream.flush().await
    }

    /// A real, silent MP3: 128 kbps, 44.1 kHz, mono, the default of Fish Audio.
    fn silent_mp3(seconds: usize) -> Vec<u8> {
        let mut frame = vec![0u8; 417];
        frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0xC0]);
        frame.repeat(seconds * 44_100 / 1152 + 1)
    }

    /// Silence as this system gets it from Fish Audio.
    fn silence(seconds: usize) -> Vec<u8> {
        if FORMAT == "mp3" { silent_mp3(seconds) } else { output::wav(44_100, vec![0.; 44_100 * seconds]) }
    }

    /// Ignores its input and lasts longer than any test.
    fn lasting() -> Player {
        #[cfg(unix)]
        return Player::Program { program: "/bin/sleep", args: &["30"] };
        #[cfg(not(unix))]
        Player::Scripted(Duration::from_secs(30), None)
    }

    /// The same, with a length of its own to look for among the programs that run.
    fn lasting_apart(_seconds: &'static str) -> Player {
        #[cfg(unix)]
        return Player::Program { program: "/bin/sleep", args: Box::leak(Box::new([_seconds])) };
        #[cfg(not(unix))]
        lasting()
    }

    fn quick() -> Player {
        #[cfg(unix)]
        return Player::Program { program: "/usr/bin/true", args: &[] };
        #[cfg(not(unix))]
        Player::Scripted(Duration::ZERO, None)
    }

    fn failing() -> Player {
        #[cfg(unix)]
        return Player::Program { program: "/usr/bin/false", args: &[] };
        #[cfg(not(unix))]
        Player::Scripted(Duration::ZERO, Some("no device"))
    }

    fn speaker(server: &Server, player: Player) -> FishSpeaker {
        FishSpeaker::with(SpeechFeedbackGuard::default(), &server.endpoint, false, player)
    }

    fn config() -> AppConfig {
        AppConfig {
            fish_api_key: KEY.into(),
            fish_model: FISH_MODEL_PRO.into(),
            fish_voice_ultron: " voice-u ".into(),
            ..AppConfig::default()
        }
    }

    async fn until(ready: impl Fn() -> bool) {
        tokio::time::timeout(Duration::from_secs(10), async {
            while !ready() {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .expect("nothing happened for ten seconds");
    }

    /// Tells whether a player goes on after its phrase has let go of it.
    enum Watched {
        #[cfg(unix)]
        Process(u32),
        Line(Sound),
        #[cfg(not(unix))]
        Scripted(Arc<std::sync::atomic::AtomicBool>),
    }

    fn watched(speaker: &FishSpeaker) -> Watched {
        match &speaker.inner.turns.lock().current.as_ref().unwrap().playing.as_ref().unwrap().player {
            #[cfg(unix)]
            Playback::Program(player) => Watched::Process(player.id()),
            Playback::Line(sound) => Watched::Line(sound.clone()),
            #[cfg(not(unix))]
            Playback::Scripted(_, _, stopped) => Watched::Scripted(Arc::clone(stopped)),
        }
    }

    impl Watched {
        fn is_running(&self) -> bool {
            match self {
                #[cfg(unix)]
                Self::Process(pid) => Command::new("/bin/ps").args(["-p", &pid.to_string()]).stdout(Stdio::null()).status().unwrap().success(),
                Self::Line(sound) => !sound.is_stopped(),
                #[cfg(not(unix))]
                Self::Scripted(stopped) => !stopped.load(Ordering::SeqCst),
            }
        }
    }

    #[cfg(unix)]
    fn has_child(command: &str) -> bool {
        let own = std::process::id().to_string();
        Command::new("/usr/bin/pgrep").args(["-P", &own, "-f", command]).stdout(Stdio::null()).status().unwrap().success()
    }

    #[cfg(target_os = "macos")]
    fn named_clips() -> usize {
        let prefix = format!("buadive-voice-{}-", std::process::id());
        let entries = std::fs::read_dir(std::env::temp_dir()).unwrap();
        entries.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&prefix)).count()
    }

    #[test]
    fn the_body_leaves_out_an_empty_voice() {
        let mut cfg = config();
        let body = |cfg: &AppConfig, profile| {
            serde_json::to_value(&SpeechRequest::new(cfg, profile, "  Ciao, è pronto.  ").unwrap().body).unwrap()
        };
        assert_eq!(
            body(&cfg, VoiceProfile::Ultron),
            json!({ "text": "Ciao, è pronto.", "format": FORMAT, "latency": "normal", "reference_id": "voice-u" })
        );
        cfg.fish_voice_ultron = "  ".into();
        assert_eq!(
            body(&cfg, VoiceProfile::Ultron),
            json!({ "text": "Ciao, è pronto.", "format": FORMAT, "latency": "normal" })
        );
    }

    #[test]
    fn note_links_are_read_and_directions_stay() {
        for (text, read) in [
            ("Ho scritto a [[Rossi Srl|il cliente]] e a [[Bianchi]].", "Ho scritto a il cliente e a Bianchi."),
            ("Apri [il listino](listino.md) (nuovo).", "Apri il listino (nuovo)."),
            ("[sussurrando] Ecco [[Rossi]].", "[sussurrando] Ecco Rossi."),
            ("[calmo] Fatto.", "[calmo] Fatto."),
            ("Guarda ![[foto.png]] e ![logo](logo.png) qui", "Guarda  e  qui"),
            ("Aperta [[ e mai chiusa", "Aperta [[ e mai chiusa"),
            (HARD_ITALIAN_SAMPLE, HARD_ITALIAN_SAMPLE),
        ] {
            assert_eq!(without_links(text), read);
        }
    }

    #[tokio::test]
    async fn every_profile_sends_its_voice_and_the_figures_add_up() {
        let mp3 = silence(1);
        let server = Server::start(vec![Reply::Audio(mp3.clone(), 0); 2]).await;
        let speaker = speaker(&server, lasting());
        let cfg = config();
        for (profile, voice) in [
            (VoiceProfile::Ultron, Some("voice-u")),
            (VoiceProfile::Clone, None),
        ] {
            let clip = speaker.synthesize(&cfg, profile, HARD_ITALIAN_SAMPLE).await.unwrap();
            assert_eq!((clip.audio, clip.model, clip.profile), (mp3.clone(), FISH_MODEL_PRO, profile));
            assert_eq!(clip.bytes_in, HARD_ITALIAN_SAMPLE.len() as u64);
            assert!(clip.ttfa_ms <= clip.total_ms);
            let requests = server.requests.lock();
            let request = requests.last().unwrap();
            assert!(request.head.starts_with("POST /v1/tts HTTP/1.1\r\n"));
            assert_eq!(request.header("authorization"), Some(&*format!("Bearer {KEY}")));
            assert_eq!(request.header("model"), Some("s3-pro"));
            assert_eq!(request.header("content-type"), Some("application/json"));
            assert_eq!(request.body.get("reference_id").and_then(Value::as_str), voice, "{profile:?}");
        }
        let stats = speaker.stats();
        let bytes = 2 * HARD_ITALIAN_SAMPLE.len() as u64;
        assert_eq!((stats.requests, stats.failed_requests, stats.bytes_in), (2, 0, bytes));
        assert_eq!(stats.audio_bytes, 2 * mp3.len() as u64);
        assert!((stats.estimated_usd - bytes as f64 * 15e-6).abs() < 1e-12);
        assert_eq!((&*stats.last_model, stats.last_profile), (FISH_MODEL_PRO, VoiceProfile::Clone));
        assert!(stats.last_ttfa_ms.is_some());
        assert_eq!(server.connections.load(Ordering::SeqCst), 1, "the connection stays warm");
        assert_eq!(serde_json::from_value::<FishUsageStats>(serde_json::to_value(&stats).unwrap()).unwrap(), stats);
    }

    #[tokio::test]
    async fn a_misspelled_model_is_never_sent() {
        let server = Server::start(vec![Reply::Audio(silence(1), 0); 2]).await;
        let speaker = speaker(&server, lasting());
        for saved in ["s3-pro-fre", "s2-pro"] {
            let cfg = AppConfig { fish_model: saved.into(), ..config() };
            let clip = speaker.synthesize(&cfg, VoiceProfile::Ultron, "Ciao").await.unwrap();
            assert_eq!((clip.model, clip.estimated_usd), (FISH_MODEL_FREE, 0.0));
            assert_eq!(server.requests.lock().last().unwrap().header("model"), Some("s3-pro-free"));
        }
        assert_eq!(speaker.stats().estimated_usd, 0.0);
    }

    #[tokio::test]
    async fn the_first_byte_is_timed_before_the_rest_of_the_audio() {
        let server = Server::start([Reply::Audio(silence(1), 300)]).await;
        let clip = speaker(&server, lasting()).synthesize(&config(), VoiceProfile::Ultron, "Ciao").await.unwrap();
        assert!(clip.total_ms >= 300, "{}", clip.total_ms);
        assert!(clip.ttfa_ms + 200 < clip.total_ms, "{} {}", clip.ttfa_ms, clip.total_ms);
    }

    #[tokio::test]
    async fn rejections_become_clear_italian_errors_without_the_key() {
        const LEAK: &str = "Bad value test-key-0123456789";
        let cases = [
            (Reply::Error(401, "Invalid Token"), "Chiave Fish Audio non valida"),
            (Reply::Error(402, "Payment Required"), "Credito Fish Audio assente"),
            (Reply::Error(429, "Too Many Requests"), "Troppe richieste a Fish Audio"),
            (Reply::Error(400, "Text contains no speakable content"), "non contiene parole da leggere"),
            (Reply::Error(400, "Reference not found"), "non trova la voce Ultron"),
            (Reply::Error(400, LEAK), "ha rifiutato la richiesta (400): Bad value ***"),
            (Reply::Error(503, "busy"), "non è disponibile in questo momento (503)"),
            (Reply::Audio(b"{\"message\":\"this is not audio\"}".to_vec(), 0), "audio valido"),
            (Reply::Audio(Vec::new(), 0), "audio valido"),
            (Reply::Cut, "si è interrotto"),
        ];
        let server = Server::start(cases.iter().map(|(reply, _)| reply.clone())).await;
        let speaker = speaker(&server, lasting());
        for (n, (_, message)) in cases.iter().enumerate() {
            let error = speaker.synthesize(&config(), VoiceProfile::Ultron, "Ciao").await.unwrap_err();
            assert!(error.to_string().contains(message), "{error}");
            assert!(!format!("{error:?}").contains(KEY), "{error:?}");
            let stats = speaker.stats();
            assert!(stats.last_error.as_deref().is_some_and(|e| e.contains(message)), "{stats:?}");
            assert_eq!(stats, FishUsageStats { failed_requests: n as u64 + 1, last_error: stats.last_error.clone(), ..Default::default() });
        }
    }

    #[tokio::test]
    async fn an_unreachable_service_is_reported() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}/v1/tts", listener.local_addr().unwrap());
        drop(listener);
        let speaker = FishSpeaker::with(SpeechFeedbackGuard::default(), &endpoint, false, lasting());
        let error = speaker.synthesize(&config(), VoiceProfile::Ultron, "Ciao").await.unwrap_err();
        assert!(error.to_string().contains("non è raggiungibile"), "{error}");
        // The real speaker refuses to send the key without encryption.
        let speaker = FishSpeaker::with(SpeechFeedbackGuard::default(), &endpoint, true, lasting());
        assert!(speaker.synthesize(&config(), VoiceProfile::Ultron, "Ciao").await.is_err());
    }

    #[tokio::test]
    async fn mistakes_are_found_before_anything_is_sent_or_silenced() {
        let server = Server::start([Reply::Audio(silence(1), 0)]).await;
        let speaker = speaker(&server, lasting());
        let cfg = config();
        let talking = tokio::spawn({
            let (speaker, cfg) = (speaker.clone(), cfg.clone());
            async move { speaker.speak(&cfg, "Prima frase").await.unwrap() }
        });
        until(|| speaker.is_speaking()).await;

        for text in ["", "  \n", "...", "[sospira]"] {
            let error = speaker.speak(&cfg, text).await.unwrap_err();
            assert_eq!(error.to_string(), NOTHING_TO_READ, "{text:?}");
        }
        let broken = AppConfig { fish_api_key: "key\nwith a line break".into(), ..config() };
        assert_eq!(speaker.speak(&broken, "Ciao").await.unwrap_err().to_string(), INVALID_KEY);
        let free = AppConfig { fish_model: FISH_MODEL_FREE.into(), ..config() };
        assert!(speaker.speak(&free, &"a".repeat(65_537)).await.unwrap_err().to_string().contains("troppo lungo"));
        assert!(SpeechRequest::new(&cfg, VoiceProfile::Ultron, &"a".repeat(65_537)).is_ok());
        let off = AppConfig { fish_tts_enabled: false, ..config() };
        assert_eq!(speaker.speak(&off, "Ciao").await.unwrap(), SpeakOutcome::Disabled);
        if std::env::var_os("FISH_AUDIO_API_KEY").is_none() {
            let error = speaker.speak(&AppConfig::default(), "Ciao").await.unwrap_err();
            assert!(error.to_string().contains("Manca la chiave"), "{error}");
        }

        assert!(speaker.is_speaking(), "the phrase in progress goes on");
        assert_eq!((server.requests.lock().len(), speaker.stats().failed_requests), (1, 0));
        assert!(speaker.stop());
        assert_eq!(talking.await.unwrap(), SpeakOutcome::Interrupted);
    }

    #[tokio::test]
    async fn no_audio_starts_after_a_stop_during_the_synthesis() {
        for reply in [Reply::Silence, Reply::HalfAudio] {
            let server = Server::start([reply]).await;
            let speaker = speaker(&server, lasting());
            let (task, cfg) = (speaker.clone(), config());
            let speech = tokio::spawn(async move { task.speak(&cfg, "Ciao").await.unwrap() });
            server.wait_for_requests(1).await;
            assert!(!speaker.is_speaking());
            assert!(speaker.stop());
            assert!(!speaker.stop(), "already stopped");
            assert_eq!(speech.await.unwrap(), SpeakOutcome::Interrupted);
            assert!(!speaker.is_speaking());
            // Neither a success nor a failure of the service.
            assert_eq!(speaker.stats(), FishUsageStats::default());
        }
    }

    #[tokio::test]
    async fn a_stop_between_synthesis_and_playback_wins() {
        let server = Server::start([]).await;
        let speaker = speaker(&server, lasting_apart("31.7"));
        let mut turn = speaker.inner.begin();
        assert!(speaker.stop());
        assert_eq!(turn.play(&silence(1), "Ciao", true).await.unwrap(), SpeakOutcome::Interrupted);
        assert!(!speaker.is_speaking() && !speaker.inner.guard.is_audible());
        #[cfg(unix)]
        assert!(!has_child("sleep 31.7"));
    }

    #[tokio::test]
    async fn a_new_phrase_replaces_the_one_in_progress() {
        let server = Server::start(vec![Reply::Audio(silence(1), 0); 2]).await;
        let speaker = speaker(&server, lasting());
        let say = |text: &'static str| {
            let (speaker, cfg) = (speaker.clone(), config());
            tokio::spawn(async move { speaker.speak_as(&cfg, VoiceProfile::Ultron, text).await.unwrap() })
        };
        let first = say("Prima frase");
        until(|| speaker.is_speaking()).await;
        let first_player = watched(&speaker);
        let second = say("Seconda frase");
        assert_eq!(first.await.unwrap(), SpeakOutcome::Superseded);
        assert!(!first_player.is_running());
        until(|| speaker.is_speaking()).await;
        assert!(speaker.inner.guard.is_likely_self_echo("seconda frase", false));
        assert!(speaker.stop());
        assert_eq!(second.await.unwrap(), SpeakOutcome::Interrupted);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn many_phrases_and_stops_at_once_leave_nothing_playing() {
        let server = Server::start([]).await;
        let speaker = speaker(&server, lasting_apart("32.3"));
        let clip = FishClip {
            audio: silence(1), ttfa_ms: 0, total_ms: 0, bytes_in: 0, estimated_usd: 0.0,
            model: FISH_MODEL_FREE, profile: VoiceProfile::Ultron,
        };
        let phrases: Vec<_> = (0..24)
            .map(|n| {
                let (speaker, clip) = (speaker.clone(), clip.clone());
                tokio::spawn(async move {
                    if n % 5 == 4 {
                        speaker.stop();
                    }
                    speaker.play(&clip, "Ciao").await.unwrap()
                })
            })
            .collect();
        let started = Instant::now();
        while !phrases.iter().all(|p| p.is_finished()) {
            assert!(started.elapsed() < Duration::from_secs(20), "a phrase never ended");
            // Only the last one may still be playing.
            if phrases.iter().filter(|p| !p.is_finished()).count() == 1 {
                speaker.stop();
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        for phrase in phrases {
            assert!(matches!(phrase.await.unwrap(), SpeakOutcome::Superseded | SpeakOutcome::Interrupted));
        }
        assert!(!speaker.is_speaking() && !speaker.inner.guard.is_speaking());
        #[cfg(unix)]
        assert!(!has_child("sleep 32.3"));
    }

    #[tokio::test]
    async fn dropping_the_speech_silences_it() {
        let server = Server::start([Reply::Audio(silence(1), 0)]).await;
        let speaker = speaker(&server, lasting());
        let (task, cfg) = (speaker.clone(), config());
        let speech = tokio::spawn(async move { task.speak(&cfg, "Ciao").await });
        until(|| speaker.is_speaking()).await;
        let player = watched(&speaker);
        speech.abort();
        assert!(speech.await.unwrap_err().is_cancelled());
        assert!(!speaker.is_speaking() && !player.is_running());
    }

    #[test]
    fn a_long_reply_is_split_where_a_voice_breathes() {
        assert_eq!(pieces("Fatto."), ["Fatto."]);
        assert_eq!(pieces(HARD_ITALIAN_SAMPLE), [HARD_ITALIAN_SAMPLE]);
        assert_eq!(pieces("Ecco la chat. Papà ti ha mandato una foto alle 21:14."), ["Ecco la chat.", "Papà ti ha mandato una foto alle 21:14."]);
        assert_eq!(pieces("Ho scritto al Dott. Rossi. Ti rispondo dopo."), ["Ho scritto al Dott. Rossi.", "Ti rispondo dopo."]);
        let price = "Un iPhone 18 Pro da 256 gigabyte costa circa 1.320 euro nei prezzi più bassi; su MediaWorld è a 1.489 euro, e Apple lo vende da 1.500 euro.";
        assert_eq!(pieces(price), ["Un iPhone 18 Pro da 256 gigabyte costa circa 1.320 euro nei prezzi più bassi;", "su MediaWorld è a 1.489 euro, e Apple lo vende da 1.500 euro."]);
        assert_eq!(pieces("Un iPhone 18 Pro costa da circa 1.320 euro in su, con il modello base da 256 GB. Il 512 GB parte da circa 1.528 euro.")[0], "Un iPhone 18 Pro costa da circa 1.320 euro in su,");
        let news = "Ho finito la ricerca. La notizia della settimana è il furto a Google di codice di due modelli Gemini 4, avvenuto tra il 24 e il 25 dicembre e reso noto il 29. Se vuoi ti apro la pagina.";
        assert!(pieces(news).iter().all(|p| p.chars().count() <= 120) && pieces(news)[0] == "Ho finito la ricerca." && pieces(news).join(" ") == news, "{:?}", pieces(news));
        assert_eq!(pieces("Sì. Ok."), ["Sì. Ok."], "too short to be worth two requests");
        let long = format!("Prima frase della risposta. {}", "Una frase abbastanza lunga da stare in un pezzo. ".repeat(6));
        let parts = pieces(&long);
        assert_eq!(parts[0], "Prima frase della risposta.");
        assert_eq!(parts.join(" "), long.trim());
        assert!(parts.len() == 4 && parts[1..].iter().all(|p| p.len() < 160), "{parts:?}");
    }

    #[tokio::test]
    async fn the_pieces_of_a_reply_follow_each_other_and_a_stop_ends_them_all() {
        let audio = || Reply::Audio(silence(1), 0);
        let server = Server::start([audio(), audio()]).await;
        let fast = speaker(&server, quick());
        assert_eq!(fast.speak(&config(), "Ecco la chat con papà. Ti ha mandato una foto.").await.unwrap(), SpeakOutcome::Finished);
        let sent: Vec<_> = server.requests.lock().iter().map(|r| r.body["text"].as_str().unwrap().to_owned()).collect();
        assert_eq!(sent, ["Ecco la chat con papà.", "Ti ha mandato una foto."]);
        assert!(!fast.is_speaking() && !fast.inner.guard.is_speaking());

        let server = Server::start([audio(), audio()]).await;
        let slow = speaker(&server, lasting());
        let (task, cfg) = (slow.clone(), config());
        let speech = tokio::spawn(async move { task.speak(&cfg, "Ecco la chat con papà. Ti ha mandato una foto.").await });
        until(|| slow.is_speaking()).await;
        assert!(slow.stop());
        assert_eq!(speech.await.unwrap().unwrap(), SpeakOutcome::Interrupted);
        assert!(!slow.is_speaking());
    }

    #[tokio::test]
    async fn a_ready_phrase_needs_no_request_even_after_a_restart() {
        let folder = std::env::temp_dir().join(format!("buadive-ready-{}", std::process::id()));
        let server = Server::start([Reply::Audio(silence(1), 0)]).await;
        let cfg = config();
        let first = speaker(&server, quick());
        assert!(!first.is_ready(&cfg, "Un attimo."));
        first.prepare(&cfg, cfg.active_voice_profile, &["Un attimo."], Some(&folder)).await.unwrap();
        assert!(first.is_ready(&cfg, "Un attimo."));
        let second = speaker(&server, quick());
        second.prepare(&cfg, cfg.active_voice_profile, &["Un attimo."], Some(&folder)).await.unwrap();
        assert_eq!(second.speak(&cfg, "Un attimo.").await.unwrap(), SpeakOutcome::Finished);
        assert_eq!(server.requests.lock().len(), 1);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn the_exit_of_the_player_ends_the_phrase() {
        let server = Server::start([]).await;
        let done = speaker(&server, quick());
        assert_eq!(done.inner.begin().play(b"", "Ciao", true).await.unwrap(), SpeakOutcome::Finished);
        assert!(!done.is_speaking() && !done.stop() && !done.inner.guard.is_speaking());
        assert!(done.inner.guard.is_audible(), "the echo of the last word");
        let failed = speaker(&server, failing());
        let error = failed.inner.begin().play(b"", "Ciao", true).await.unwrap_err();
        assert!(error.to_string().contains("Riproduzione audio non riuscita"), "{error}");
        assert!(!failed.is_speaking());
    }

    #[tokio::test]
    async fn every_silent_reply_leaves_its_reason() {
        let audio = || Reply::Audio(silence(1), 0);
        let server = Server::start([audio(), audio()]).await;
        let heard = |speaker: &FishSpeaker| speaker.stats().last_error;

        let deaf = speaker(&server, failing());
        assert!(deaf.speak(&config(), "Ciao").await.is_err());
        assert!(heard(&deaf).is_some_and(|e| e.contains("Riproduzione audio non riuscita")));
        assert_eq!(deaf.stats().failed_requests, 0, "the request itself was fine");
        assert_eq!(deaf.speak(&AppConfig { fish_tts_enabled: false, ..config() }, "Ciao").await.unwrap(), SpeakOutcome::Disabled);
        assert_eq!(heard(&deaf), None, "silence was asked for");

        let working = speaker(&server, quick());
        assert!(working.speak(&AppConfig { fish_api_key: "non è una chiave\n".into(), ..config() }, "Ciao").await.is_err());
        assert!(heard(&working).is_some());
        assert_eq!(working.speak(&config(), "Ciao").await.unwrap(), SpeakOutcome::Finished);
        assert_eq!(heard(&working), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_clip_file_is_private_and_has_no_name() {
        use std::io::Read;
        use std::os::unix::fs::MetadataExt;
        let mut file = unnamed_file(b"audio").unwrap();
        let info = file.metadata().unwrap();
        assert_eq!((info.mode() & 0o777, info.nlink()), (0o600, 0));
        let mut text = String::new();
        file.read_to_string(&mut text).unwrap();
        assert_eq!(text, "audio");
    }

    #[tokio::test]
    async fn a_recording_goes_along_with_the_text() {
        let folder = Folder::new();
        folder.file("anna/campione.mp3", silent_mp3(1)).file("anna/testo.txt", "Ciao, sono Anna.");
        let server = Server::start([Reply::Audio(silence(1), 0), Reply::Error(400, "Reference Audio is not valid, please check your reference audio")]).await;
        let speaker = speaker(&server, lasting());
        let cfg = AppConfig { fish_voice_ultron: "campione:anna".into(), voice_samples_dir: folder.0.clone(), ..config() };
        let clip = speaker.synthesize(&cfg, VoiceProfile::Ultron, "È pronto.").await.unwrap();
        assert_eq!(clip.bytes_in, 10, "only the text is paid for");
        {
            let requests = server.requests.lock();
            assert_eq!((requests[0].header("content-type"), requests[0].header("model")), (Some("application/msgpack"), Some("s3-pro")));
            assert_eq!(requests[0].body, json!({
                "text": "È pronto.", "format": FORMAT, "latency": "normal",
                "references": [{ "audio": silent_mp3(1).len(), "text": "Ciao, sono Anna." }],
            }));
        }
        let error = speaker.synthesize(&cfg, VoiceProfile::Ultron, "Ciao").await.unwrap_err();
        assert!(error.to_string().contains("campione della voce anna"), "{error}");
        let missing = AppConfig { fish_voice_ultron: "campione:marco".into(), ..cfg.clone() };
        assert!(speaker.speak(&missing, "Ciao").await.unwrap_err().to_string().contains("Non trovo la voce «marco»"));
        assert_eq!(server.requests.lock().len(), 2, "nothing is sent for a voice that is not there");

        let id = |cfg: &AppConfig| SpeechRequest::new(cfg, VoiceProfile::Ultron, "Un attimo.").unwrap().id();
        let before = id(&cfg);
        assert_ne!(before, id(&config()));
        folder.file("anna/testo.txt", "Ciao, sono Anna!");
        assert_ne!(before, id(&cfg), "phrases kept on disk are in the old voice");
    }

    /// The real line to the sound card, with silence. On a server without one the reason is given.
    #[tokio::test]
    async fn the_line_to_the_sound_card_plays_stops_and_reports() {
        let server = Server::start([]).await;
        let speaker = speaker(&server, Player::Line(Output::default()));
        let second = output::wav(44_100, vec![0.; 44_100]);
        match speaker.inner.begin().play(&second, "Ciao", true).await {
            Ok(outcome) => assert_eq!(outcome, SpeakOutcome::Finished),
            Err(error) => return assert!(error.to_string().contains("Non trovo casse"), "{error}"),
        }
        let talking = tokio::spawn({
            let speaker = speaker.clone();
            async move { speaker.inner.begin().play(&output::wav(44_100, vec![0.; 441_000]), "Ciao", true).await.unwrap() }
        });
        until(|| speaker.is_speaking()).await;
        let player = watched(&speaker);
        let asked = Instant::now();
        assert!(speaker.stop());
        assert!(asked.elapsed() < Duration::from_millis(20) && !player.is_running());
        assert_eq!(talking.await.unwrap(), SpeakOutcome::Interrupted);
        assert!(speaker.inner.begin().play(b"this is not audio", "Ciao", true).await.is_err());
    }

    /// Text to sound to silence with the real player and a silent MP3.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn barge_in_ends_the_real_player_within_20_ms() {
        const ROUNDS: usize = 7;
        let server = Server::start(vec![Reply::Audio(silence(20), 0); ROUNDS]).await;
        let guard = SpeechFeedbackGuard::default();
        let speaker = FishSpeaker::with(guard.clone(), &server.endpoint, false, system_player());
        let mut times = Vec::new();
        for _ in 0..ROUNDS {
            let (task, cfg) = (speaker.clone(), config());
            let speech = tokio::spawn(async move { task.speak(&cfg, HARD_ITALIAN_SAMPLE).await.unwrap() });
            until(|| speaker.is_speaking()).await;
            tokio::time::sleep(Duration::from_millis(300)).await;
            let player = watched(&speaker);
            assert!(player.is_running() && guard.is_speaking());
            assert_eq!(named_clips(), 0);
            let asked = Instant::now();
            assert!(guard.cancel_on_barge_in());
            times.push(asked.elapsed());
            // `cancel_on_barge_in` waits for the exit, so its duration includes it.
            assert!(!player.is_running());
            assert_eq!(speech.await.unwrap(), SpeakOutcome::Interrupted);
        }
        times.sort();
        println!("stop to exit of afplay: median {:?}, longest {:?}", times[ROUNDS / 2], times[ROUNDS - 1]);
        assert!(times[ROUNDS / 2] < Duration::from_millis(20), "{times:?}");
        assert_eq!(named_clips(), 0);
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn the_real_player_reports_the_end_and_refuses_noise() {
        let server = Server::start([]).await;
        let speaker = speaker(&server, system_player());
        assert_eq!(speaker.inner.begin().play(&silence(1), "Ciao", true).await.unwrap(), SpeakOutcome::Finished);
        assert!(speaker.inner.begin().play(b"this is not audio", "Ciao", true).await.is_err());
        assert_eq!(named_clips(), 0);
    }

    #[test]
    fn mp3_headers() {
        assert!(is_mp3(&silent_mp3(1)));
        assert!(is_mp3(b"ID3\x04\x00\x00\x00\x00\x00\x23TSSE"));
        // MPEG-2 Layer III at 64 kbps and 24 kHz, without checksum.
        assert!(is_mp3(&[0xFF, 0xF3, 0x84, 0xC4]));
        for bytes in [
            &b""[..], b"ID3", b"RIFF\0\0\0\0WAVE", b"{\"status\":401}", b"OggS\0\0\0\0",
            &[0xFF, 0xFB], &[0xFF, 0xF1, 0x50, 0x80], &[0xFF, 0xEB, 0x90, 0xC0],
            &[0xFF, 0xFB, 0xF0, 0xC0], &[0xFF, 0xFB, 0x9C, 0xC0], &[0xFF; 8],
        ] {
            assert!(!is_mp3(bytes), "{bytes:?}");
        }
    }

    #[test]
    fn prices() {
        assert_eq!(estimated_usd(FISH_MODEL_PRO, 1_000_000), 15.0);
        assert_eq!(estimated_usd(FISH_MODEL_FREE, 1_000_000), 0.0);
        assert_eq!(estimated_usd("s3-pro-fre", 1_000_000), 15.0, "billed as s3-pro");
    }

    /// Needs the network: `cargo test -p buadive-voice live_ -- --ignored`. Sends an invalid key,
    /// or the one in `BUADIVE_LIVE_FISH_KEY`.
    #[tokio::test]
    #[ignore = "calls api.fish.audio"]
    async fn live_answer_is_audio_or_a_clear_error() {
        let key = std::env::var("BUADIVE_LIVE_FISH_KEY").unwrap_or_else(|_| "not-a-real-key".into());
        let cfg = AppConfig { fish_api_key: key.clone(), fish_model: FISH_MODEL_FREE.into(), ..AppConfig::default() };
        let speaker = FishSpeaker::new(SpeechFeedbackGuard::default());
        match speaker.synthesize(&cfg, VoiceProfile::Ultron, HARD_ITALIAN_SAMPLE).await {
            Ok(clip) => {
                println!("{} bytes, first byte after {} ms, total {} ms", clip.audio.len(), clip.ttfa_ms, clip.total_ms);
                assert!(is_audio(&clip.audio) && clip.audio.len() > 4096);
            }
            Err(error) => {
                println!("{error}");
                assert!(!format!("{error:?}").contains(&key), "the error shows the key");
                assert_eq!(error.to_string(), INVALID_KEY);
            }
        }
    }

    /// Compares voices with the real service and plays nothing. `BUADIVE_LIVE_FISH_KEY` is the key,
    /// `BUADIVE_LIVE_VOICES` a folder of recordings and `BUADIVE_LIVE_ID` an id of Fish Audio.
    /// `BUADIVE_LIVE_OUT` is a folder for what they say.
    #[tokio::test]
    #[ignore = "calls api.fish.audio"]
    async fn live_recordings_answer_as_fast_as_a_voice_of_fish_audio() {
        const PHRASES: [&str; 8] = [
            "Ciao, dimmi pure.", "Ecco la chat con papà.", "Ho aperto Blender e comincio a disegnare la casa.",
            "Domani hai tre appuntamenti, il primo alle nove e mezza.", "Non trovo quella finestra. Vuoi che la riapra?",
            "Ho finito la ricerca: la notizia della settimana è il nuovo modello di Google.",
            "Il documento è salvato sulla scrivania, nella cartella dei progetti.", "Un attimo, ci penso.",
        ];
        let var = |name: &str| std::env::var(name).unwrap_or_default();
        let folder = std::path::PathBuf::from(var("BUADIVE_LIVE_VOICES"));
        let voices: Vec<String> = [var("BUADIVE_LIVE_ID")].into_iter().filter(|id| !id.is_empty())
            .chain(crate::sample_voices(&folder).into_iter().inspect(|voice| println!("{voice:?}")).map(|voice| voice.choice)).collect();
        let speaker = FishSpeaker::new(SpeechFeedbackGuard::default());
        let cfg = |voice: &str| AppConfig {
            fish_api_key: var("BUADIVE_LIVE_FISH_KEY"), fish_model: FISH_MODEL_PRO.into(), fish_voice_ultron: voice.into(),
            voice_samples_dir: folder.clone(), ..AppConfig::default()
        };
        let mut times = vec![Vec::new(); voices.len()];
        for (n, phrase) in PHRASES.iter().enumerate() {
            for (voice, times) in voices.iter().zip(&mut times) {
                let clip = speaker.synthesize(&cfg(voice), VoiceProfile::Ultron, phrase).await.unwrap();
                assert!(is_audio(&clip.audio));
                times.push((clip.total_ms, clip.ttfa_ms));
                if let Some(out) = std::env::var_os("BUADIVE_LIVE_OUT") {
                    std::fs::write(Path::new(&out).join(format!("{}-{n}.{FORMAT}", voice.replace(':', "-"))), &clip.audio).unwrap();
                }
            }
        }
        for (voice, mut times) in voices.iter().zip(times) {
            times.sort_unstable();
            println!("{voice}: ready after {} ms, at worst {} ms", times[times.len() / 2].0, times[times.len() - 1].0);
        }
        println!("{:.4} dollars", speaker.stats().estimated_usd);
    }
}
