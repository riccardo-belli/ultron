//! Voices made from a short recording kept on this computer. Nothing is created on Fish Audio: the
//! recording goes along with every phrase.
//!
//! Each voice is a folder in `<data>/voci`, and its name is the name of the folder:
//!
//! ```text
//! voci/riccardo/campione.mp3     10 to 30 seconds of one person speaking, without music
//! voci/riccardo/testo.txt        the words heard in it, as they are said
//! voci/riccardo/campione-2.mp3   up to two more, each with its own text
//! voci/riccardo/testo-2.txt
//! ```
//!
//! A recording can be mp3, wav, flac, m4a or opus. An mp3 is best: it is sent every time, and a wav of
//! 26 seconds makes each phrase wait almost a second more.
//!
//! What the user chooses, in `ULTRON_VOCE`, is either an id of Fish Audio or `campione:<name>`. It goes
//! in `AppConfig::fish_voice_ultron` as it is. `VoiceChoice::parse` says what it means, `sample_voices`
//! lists the voices there are and `load_sample_voice` checks one and says what the user has to fix.
//! They are looked for in `AppConfig::voice_samples_dir`.
use anyhow::{Context, Result, anyhow, bail};
use parking_lot::Mutex;
use serde::Serialize;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

pub const SAMPLE_PREFIX: &str = "campione:";
const MOST_CLIPS: usize = 3;
/// A minute of uncompressed speech.
const MOST_BYTES: u64 = 6 * 1024 * 1024;
const MOST_CHARS: usize = 3000;
/// The first one that is there is used.
const KINDS: [&str; 5] = ["mp3", "wav", "flac", "m4a", "opus"];

/// The voice chosen by the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceChoice {
    /// Nothing chosen: the voice Fish Audio uses by itself.
    Default,
    /// The id of a voice on Fish Audio.
    Fish(String),
    /// The name of a voice in the folder of the samples.
    Sample(String),
}

impl VoiceChoice {
    pub fn parse(value: &str) -> Result<Self> {
        let value = value.trim();
        if value.is_empty() {
            return Ok(Self::Default);
        }
        let Some(name) = value.get(..SAMPLE_PREFIX.len()).filter(|start| start.eq_ignore_ascii_case(SAMPLE_PREFIX)).map(|_| value[SAMPLE_PREFIX.len()..].trim()) else {
            return Ok(Self::Fish(value.to_owned()));
        };
        if !is_name(name) {
            bail!("Il nome della voce «{name}» non va bene. Usa lettere, numeri, spazi, trattini.");
        }
        Ok(Self::Sample(name.to_owned()))
    }
}

/// The value to keep in `ULTRON_VOCE`.
impl fmt::Display for VoiceChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Default => Ok(()),
            Self::Fish(id) => f.write_str(id),
            Self::Sample(name) => write!(f, "{SAMPLE_PREFIX}{name}"),
        }
    }
}

/// The name becomes part of a path, so it can't lead anywhere else. Windows also keeps some for itself.
fn is_name(name: &str) -> bool {
    let reserved = |name: &str| {
        let name = name.to_ascii_lowercase();
        matches!(&*name, "con" | "prn" | "aux" | "nul") || (name.len() == 4 && (name.starts_with("com") || name.starts_with("lpt")) && name.ends_with(|c: char| c.is_ascii_digit()))
    };
    !name.is_empty() && name.chars().count() <= 60 && name.trim() == name && !reserved(name)
        && name.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '\''))
}

/// One line of a list to choose from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SampleVoiceInfo {
    pub name: String,
    /// The value for `ULTRON_VOCE`.
    pub choice: String,
    pub clips: usize,
    /// Sent with every phrase.
    pub bytes: u64,
    /// What to fix before it can speak.
    pub problem: Option<String>,
}

/// Every voice in `folder`, by name, also those that still miss something.
pub fn sample_voices(folder: &Path) -> Vec<SampleVoiceInfo> {
    let mut names: Vec<String> = std::fs::read_dir(folder).into_iter().flatten().flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_name(name))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.into_iter().map(|name| {
        let voice = load_sample_voice(folder, &name);
        let (clips, bytes) = voice.as_ref().map_or((0, 0), |voice| (voice.clips, voice.bytes));
        SampleVoiceInfo { choice: VoiceChoice::Sample(name.clone()).to_string(), name, clips, bytes, problem: voice.err().map(|e| e.to_string()) }
    }).collect()
}

/// A checked voice, ready to be sent.
#[derive(Debug)]
pub struct SampleVoice {
    pub name: String,
    pub clips: usize,
    pub bytes: u64,
    /// The `references` of a request, already in MessagePack.
    references: Vec<u8>,
    /// Changes with the recordings and their words.
    pub(crate) id: u64,
}

/// What the files looked like when they were read.
type Stamp = Vec<(PathBuf, u64, Option<SystemTime>)>;

/// The voice `name` of `folder`. It is read again only after its files have changed.
pub fn load_sample_voice(folder: &Path, name: &str) -> Result<Arc<SampleVoice>> {
    static LOADED: Mutex<Vec<(Stamp, Arc<SampleVoice>)>> = Mutex::new(Vec::new());
    let files = files_of(folder, name)?;
    let stamp: Stamp = files.iter().flat_map(|(audio, text)| [audio, text]).map(|path| {
        let info = path.metadata().ok();
        (path.clone(), info.as_ref().map_or(0, std::fs::Metadata::len), info.and_then(|info| info.modified().ok()))
    }).collect();
    if let Some((_, voice)) = LOADED.lock().iter().find(|(known, _)| *known == stamp) {
        return Ok(Arc::clone(voice));
    }
    let mut clips = Vec::new();
    for (audio, text) in &files {
        clips.push((read_audio(audio)?, read_text(text, audio)?));
    }
    let references = references(&clips);
    let voice = Arc::new(SampleVoice {
        name: name.to_owned(),
        clips: clips.len(),
        bytes: clips.iter().map(|(audio, _)| audio.len() as u64).sum(),
        id: buadive_core::fnv1a_64(&references),
        references,
    });
    let mut loaded = LOADED.lock();
    loaded.retain(|(known, _)| known.first().map(|f| &f.0) != stamp.first().map(|f| &f.0));
    loaded.push((stamp, Arc::clone(&voice)));
    Ok(voice)
}

/// The recordings of a voice, each with the file of its words.
fn files_of(folder: &Path, name: &str) -> Result<Vec<(PathBuf, PathBuf)>> {
    if !is_name(name) {
        bail!("Il nome della voce «{name}» non va bene. Usa lettere, numeri, spazi, trattini.");
    }
    let dir = folder.join(name);
    if !dir.is_dir() {
        bail!("Non trovo la voce «{name}». Crea la cartella {} con campione.mp3 e testo.txt.", dir.display());
    }
    let files: Vec<_> = (1..=MOST_CLIPS).filter_map(|n| {
        let end = if n == 1 { String::new() } else { format!("-{n}") };
        let audio = KINDS.iter().map(|kind| dir.join(format!("campione{end}.{kind}"))).find(|path| path.is_file())?;
        Some((audio, dir.join(format!("testo{end}.txt"))))
    }).collect();
    if files.is_empty() {
        bail!("Nella voce «{name}» manca la registrazione. Metti campione.mp3 in {}.", dir.display());
    }
    Ok(files)
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn read_audio(path: &Path) -> Result<Vec<u8>> {
    let name = file_name(path);
    let size = path.metadata().map_or(0, |info| info.len());
    if size > MOST_BYTES {
        bail!("{name} pesa {} MB su un massimo di {} MB. Bastano 10-30 secondi in mp3.", size.div_ceil(1024 * 1024), MOST_BYTES / 1024 / 1024);
    }
    let audio = std::fs::read(path).with_context(|| format!("Non riesco a leggere {name}."))?;
    let known = crate::is_mp3(&audio) || audio.starts_with(b"fLaC") || audio.starts_with(b"OggS")
        || (audio.starts_with(b"RIFF") && audio.get(8..12) == Some(b"WAVE")) || audio.get(4..8) == Some(b"ftyp");
    if !known {
        bail!("{name} non è una registrazione mp3, wav, flac, m4a o opus.");
    }
    Ok(audio)
}

/// Notepad may add a mark at the beginning, or write two bytes for each letter.
fn read_text(path: &Path, audio: &Path) -> Result<String> {
    let (name, audio) = (file_name(path), file_name(audio));
    let missing = || anyhow!("Manca il testo della voce: scrivi in {name} le parole che si sentono in {audio}.");
    let bytes = std::fs::read(path).map_err(|_| missing())?;
    let text = match bytes.as_slice() {
        [0xFF, 0xFE, rest @ ..] => String::from_utf16(&rest.chunks_exact(2).map(|two| u16::from_le_bytes([two[0], two[1]])).collect::<Vec<_>>()).ok(),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        all => String::from_utf8(all.to_vec()).ok(),
    }.ok_or_else(|| anyhow!("{name} non si legge. Salvalo di nuovo scegliendo la codifica UTF-8."))?;
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if !text.chars().any(char::is_alphanumeric) {
        return Err(missing());
    }
    let long = text.chars().count();
    if long > MOST_CHARS {
        bail!("{name} è lungo {long} caratteri su un massimo di {MOST_CHARS}. Ci vanno solo le parole che si sentono in {audio}.");
    }
    Ok(text)
}

/// `[{"audio": <bytes>, "text": <words>}, …]`
fn references(clips: &[(Vec<u8>, String)]) -> Vec<u8> {
    let mut out = Vec::new();
    pack::array(&mut out, clips.len());
    for (audio, text) in clips {
        pack::map(&mut out, 2);
        pack::text(&mut out, "audio");
        pack::bytes(&mut out, audio);
        pack::text(&mut out, "text");
        pack::text(&mut out, text);
    }
    out
}

impl SampleVoice {
    /// A request in MessagePack, the only form in which Fish Audio takes a recording with the text.
    pub(crate) fn body(&self, fields: &[(&str, &str)]) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.references.len() + 1024);
        pack::map(&mut out, fields.len() + 1);
        for (name, value) in fields {
            pack::text(&mut out, name);
            pack::text(&mut out, value);
        }
        pack::text(&mut out, "references");
        out.extend_from_slice(&self.references);
        out
    }
}

/// The little of MessagePack that a request needs: <https://github.com/msgpack/msgpack/blob/master/spec.md>.
mod pack {
    /// The shortest of the forms that hold `len`: in the first byte, or after it in 1, 2 or 4 bytes.
    fn head(out: &mut Vec<u8>, len: usize, short: Option<(u8, usize)>, [one, two, four]: [Option<u8>; 3]) {
        match (short, one, two) {
            (Some((mark, most)), ..) if len <= most => out.push(mark | len as u8),
            (_, Some(mark), _) if len <= 0xFF => out.extend([mark, len as u8]),
            (_, _, Some(mark)) if len <= 0xFFFF => {
                out.push(mark);
                out.extend((len as u16).to_be_bytes());
            }
            _ => {
                out.extend(four);
                out.extend((len as u32).to_be_bytes());
            }
        }
    }

    pub fn map(out: &mut Vec<u8>, len: usize) {
        head(out, len, Some((0x80, 15)), [None, Some(0xDE), Some(0xDF)]);
    }

    pub fn array(out: &mut Vec<u8>, len: usize) {
        head(out, len, Some((0x90, 15)), [None, Some(0xDC), Some(0xDD)]);
    }

    pub fn text(out: &mut Vec<u8>, text: &str) {
        head(out, text.len(), Some((0xA0, 31)), [Some(0xD9), Some(0xDA), Some(0xDB)]);
        out.extend_from_slice(text.as_bytes());
    }

    pub fn bytes(out: &mut Vec<u8>, bytes: &[u8]) {
        head(out, bytes.len(), None, [Some(0xC4), Some(0xC5), Some(0xC6)]);
        out.extend_from_slice(bytes);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// Reads back what `pack` writes. Recordings come back as their length.
    pub(crate) fn unpack(data: &mut &[u8]) -> Value {
        fn take<'a>(data: &mut &'a [u8], len: usize) -> &'a [u8] {
            let (taken, rest) = data.split_at(len);
            *data = rest;
            taken
        }
        fn number(data: &mut &[u8], size: usize) -> usize {
            take(data, size).iter().fold(0, |n, b| n << 8 | usize::from(*b))
        }
        let mark = take(data, 1)[0];
        let (kind, len) = match mark {
            0x80..=0x8F => ('m', usize::from(mark & 15)),
            0x90..=0x9F => ('a', usize::from(mark & 15)),
            0xA0..=0xBF => ('s', usize::from(mark & 31)),
            0xC4..=0xC6 => ('b', number(data, 1 << (mark - 0xC4))),
            0xD9..=0xDB => ('s', number(data, 1 << (mark - 0xD9))),
            0xDC | 0xDD => ('a', number(data, 2 << (mark - 0xDC))),
            0xDE | 0xDF => ('m', number(data, 2 << (mark - 0xDE))),
            other => panic!("unexpected {other:#x}"),
        };
        match kind {
            'm' => (0..len).map(|_| (unpack(data).as_str().unwrap().to_owned(), unpack(data))).collect::<serde_json::Map<_, _>>().into(),
            'a' => (0..len).map(|_| unpack(data)).collect(),
            's' => String::from_utf8(take(data, len).to_vec()).unwrap().into(),
            _ => take(data, len).len().into(),
        }
    }

    /// A folder of voices that goes away at the end of the test.
    pub(crate) struct Folder(pub PathBuf);

    impl Folder {
        pub(crate) fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("buadive-voices-{}", buadive_core::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        pub(crate) fn file(&self, path: &str, bytes: impl AsRef<[u8]>) -> &Self {
            let path = path.split('/').fold(self.0.clone(), |dir, part| dir.join(part));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
            self
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const MP3: &[u8] = b"ID3\x04\x00\x00\x00\x00\x00\x23TSSE and then the sound";

    #[test]
    fn a_choice_is_an_id_or_a_sample() {
        for (value, choice) in [
            ("", VoiceChoice::Default), ("  ", VoiceChoice::Default),
            (" 9ef642777cf34d59b4ba1c4a74fe43e4 ", VoiceChoice::Fish("9ef642777cf34d59b4ba1c4a74fe43e4".into())),
            ("campione:riccardo", VoiceChoice::Sample("riccardo".into())),
            (" Campione: La mia voce ", VoiceChoice::Sample("La mia voce".into())),
            ("campione:Nicolò", VoiceChoice::Sample("Nicolò".into())),
        ] {
            assert_eq!(VoiceChoice::parse(value).unwrap(), choice, "{value:?}");
        }
        assert_eq!(VoiceChoice::Sample("riccardo".into()).to_string(), "campione:riccardo");
        for value in ["campione:", "campione:..", "campione:../altro", r"campione:..\altro", "campione:/etc", "campione:C:", "campione:.nascosta", "campione:nul", "campione:COM1"] {
            let error = VoiceChoice::parse(value).unwrap_err().to_string();
            assert!(error.contains("non va bene"), "{value:?}: {error}");
        }
    }

    #[test]
    fn a_request_holds_the_recordings_and_their_words() {
        let folder = Folder::new();
        let long = vec![b'x'; 70_000];
        folder.file("anna/campione.mp3", [MP3, &long].concat()).file("anna/testo.txt", "\u{feff}Ciao a tutti,\r\nsono Anna.\n")
            .file("anna/campione-3.wav", b"RIFF\x24\0\0\0WAVEfmt ").file("anna/testo-3.txt", "Perché no?");
        let voice = load_sample_voice(&folder.0, "anna").unwrap();
        assert_eq!((voice.clips, voice.bytes), (2, (MP3.len() + 70_000 + 16) as u64));
        let body = voice.body(&[("text", "È pronto."), ("format", "mp3")]);
        // A map of three, then "text" and its words, as the specification writes them.
        assert!(body.starts_with(b"\x83\xA4text\xAA\xC3\x88 pronto.\xA6format\xA3mp3\xAAreferences\x92\x82\xA5audio\xC6\x00\x01"), "{:x?}", &body[..64]);
        let mut rest = body.as_slice();
        assert_eq!(unpack(&mut rest), json!({
            "text": "È pronto.", "format": "mp3",
            "references": [{ "audio": MP3.len() + 70_000, "text": "Ciao a tutti, sono Anna." }, { "audio": 16, "text": "Perché no?" }],
        }));
        assert!(rest.is_empty());
    }

    #[test]
    fn every_length_has_its_own_mark() {
        for (len, mark) in [(0, 0xA0), (31, 0xBF), (32, 0xD9), (255, 0xD9), (256, 0xDA), (65_535, 0xDA), (65_536, 0xDB)] {
            let (mut out, text) = (Vec::new(), "a".repeat(len));
            pack::text(&mut out, &text);
            assert_eq!(out[0], mark, "{len}");
            assert_eq!(unpack(&mut out.as_slice()), json!(text));
        }
        for (len, mark) in [(0, 0xC4), (255, 0xC4), (256, 0xC5), (65_536, 0xC6)] {
            let mut out = Vec::new();
            pack::bytes(&mut out, &vec![0; len]);
            assert_eq!((out[0], unpack(&mut out.as_slice())), (mark, json!(len)));
        }
        let mut out = Vec::new();
        pack::map(&mut out, 16);
        pack::array(&mut out, 16);
        assert_eq!(out, [0xDE, 0, 16, 0xDC, 0, 16]);
    }

    #[test]
    fn what_is_wrong_is_said_clearly() {
        let folder = Folder::new();
        folder.file("vuota/altro.txt", "").file("muta/campione.mp3", MP3)
            .file("bianca/campione.mp3", MP3).file("bianca/testo.txt", " \n… ")
            .file("finta/campione.mp3", "not a sound").file("finta/testo.txt", "Ciao")
            .file("pesante/campione.wav", vec![0; MOST_BYTES as usize + 1]).file("pesante/testo.txt", "Ciao")
            .file("lunga/campione.mp3", MP3).file("lunga/testo.txt", "parola ".repeat(600))
            .file("latina/campione.mp3", MP3).file("latina/testo.txt", b"perch\xE9 no")
            .file("blocco/campione.mp3", MP3).file("blocco/testo.txt", b"\xFF\xFEC\0i\0a\0o\0");
        for (name, message) in [
            ("nessuna", "Non trovo la voce «nessuna»"), ("vuota", "manca la registrazione"), ("muta", "scrivi in testo.txt"),
            ("bianca", "scrivi in testo.txt"), ("finta", "non è una registrazione"), ("pesante", "pesa 7 MB su un massimo di 6"),
            ("lunga", "massimo di 3000"), ("latina", "codifica UTF-8"), ("../muta", "non va bene"),
        ] {
            let error = load_sample_voice(&folder.0, name).unwrap_err().to_string();
            assert!(error.contains(message), "{name}: {error}");
        }
        assert_eq!(load_sample_voice(&folder.0, "blocco").unwrap().clips, 1);

        let list = sample_voices(&folder.0);
        assert_eq!(list.iter().map(|v| &*v.name).collect::<Vec<_>>(), ["bianca", "blocco", "finta", "latina", "lunga", "muta", "pesante", "vuota"]);
        assert!(list.iter().all(|v| v.problem.is_none() == (v.name == "blocco")), "{list:?}");
        assert_eq!((&*list[1].choice, list[1].bytes), ("campione:blocco", MP3.len() as u64));
        assert!(sample_voices(&folder.0.join("niente")).is_empty());
    }

    #[test]
    fn a_changed_recording_is_another_voice() {
        let folder = Folder::new();
        folder.file("anna/campione.mp3", MP3).file("anna/testo.txt", "Ciao");
        let first = load_sample_voice(&folder.0, "anna").unwrap();
        assert!(Arc::ptr_eq(&first, &load_sample_voice(&folder.0, "anna").unwrap()), "read once");
        folder.file("anna/testo.txt", "Ciao a te");
        assert_ne!(load_sample_voice(&folder.0, "anna").unwrap().id, first.id);
    }
}
