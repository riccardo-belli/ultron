//! La pagina per scegliere la voce e quella della prima accensione. Girano solo su questo computer: scrivono la
//! scelta e riaccendono Ultron. Il primo ascolto di una voce la fa leggere a Fish Audio con la chiave
//! dell'utente, poi la registrazione resta nella cartella dei dati.

use crate::italiano::QualeVoce;
use crate::{sistema, voce};
use anyhow::{Context, Result, ensure};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as Via, Request, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use buadive_core::config::{FISH_MODEL_DRAMA, FISH_MODEL_PRO, VoiceFeedbackMode, VoiceProfile};
use buadive_voice::samples::load_sample_voice;
use buadive_voice::{FishSpeaker, SpeechFeedbackGuard, VoiceChoice, sample_voices};
use reflexdesk::platform::{DesktopDriver, Native};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::Mutex;

/// Con questo argomento Ultron non apre la barra: apre la pagina delle voci. Un numero dopo è la porta, e allora
/// il browser resta chiuso.
pub const PAGINA: &str = "--voci";
/// E con questo la finestra che accompagna la prima accensione: chiavi, voce, permessi. Con una porta risponde e
/// basta, senza finestra.
pub const PREPARA: &str = "--prepara";
/// Dice quali permessi ci sono e finisce. Un processo già aperto non si accorge di quelli appena dati.
pub const PERMESSI: &str = "--permessi";
const PORTA: u16 = 8794;
/// Dopo mezz'ora senza richieste si chiude da sola.
const FERMA: Duration = Duration::from_secs(30 * 60);
const MODELLI: [&str; 2] = [FISH_MODEL_PRO, FISH_MODEL_DRAMA];
/// Le prime parole che dice, appena riceve la chiave.
const SALUTO: &str = "Oh... finalmente. Adesso sì che mi senti. Piacere, Ultron.";
const FRASE: &str = "Mmh... allora, il video l'ho aperto. Marco però dice che sul codice l'intelligenza artificiale sbaglia ancora spesso. Eh, un po' ha ragione. Gli ho preparato due righe: vuoi sentirle, prima che le mandi?";

/// Nome, com'è, nome del file con la prova, voce su Fish Audio.
const VOCI: [(&str, &str, &str, &str); 6] = [
    ("Stefano", "Adulta, morbida e rilassata", "stefano", "c2733ece161747cc97af3c90e3c84673"),
    ("Enzo", "Adulta, calda e profonda", "enzo", voce::VOCE),
    ("Marco", "Giovane e pulita", "marco", "f6cbad8b89254774a495c088aeb7822e"),
    ("Darko", "Adulta, con il tono più vario", "darko", "17fa9d7008b04b05ae7e6abb0688001d"),
    ("Lorenzo", "Giovane e svelta", "lorenzo", "59ac2b0ad66641b5ab4666d3ed89e5d4"),
    ("Roberto", "Matura e autorevole", "roberto", "89f9b766ac6a4332ad26bb4e8be45d27"),
];

/// Com'è andata l'accensione.
#[derive(Clone, Copy, PartialEq)]
enum Acceso {
    Si,
    /// È partito, ma dopo un minuto non è ancora pronto.
    Parte,
    /// Quello di prima non si è chiuso.
    Resta,
    No,
}

struct Banco {
    dati: PathBuf,
    porta: u16,
    chiave: parking_lot::RwLock<String>,
    /// Il file con le chiavi.
    env: PathBuf,
    /// L'indirizzo di Fish Audio. Le prove ne hanno uno finto.
    fish: String,
    rete: reqwest::Client,
    /// I nomi già chiesti a Fish Audio.
    nomi: parking_lot::Mutex<HashMap<String, String>>,
    /// Una lettura alla volta: due insieme della stessa voce si pagherebbero due volte.
    lettura: Mutex<()>,
    riavvio: Mutex<()>,
    ultima: parking_lot::Mutex<Instant>,
    /// Spegne e riaccende Ultron. Vero quando è di nuovo pronto.
    riaccendi: fn(&Path) -> Acceso,
    chiudi: Box<dyn Fn() + Send + Sync>,
}

type Aperto = State<Arc<Banco>>;

fn errore(codice: StatusCode, testo: impl std::fmt::Display) -> Response {
    (codice, Json(json!({"errore": testo.to_string()}))).into_response()
}

/// La scelta scritta nel file: la voce, poi il modello. Nel nome di una voce ci possono essere spazi.
fn letta(scritta: &str) -> (String, &'static str) {
    let scritta = scritta.trim();
    let (voce, modello) = scritta.rsplit_once(' ').unwrap_or((scritta, ""));
    let modello_scelto = MODELLI.into_iter().find(|m| *m == modello);
    let voce = if modello_scelto.is_some() { voce } else { scritta };
    (if voce.is_empty() { voce::VOCE } else { voce }.to_owned(), modello_scelto.unwrap_or(MODELLI[0]))
}

fn registrata(voce: &str) -> bool {
    matches!(VoiceChoice::parse(voce), Ok(VoiceChoice::Sample(_)))
}

/// Nome e voce di quelle che si possono chiedere a parole: le nostre, poi le registrazioni dell'utente.
pub fn disponibili(dati: &Path) -> Vec<(String, String)> {
    let mie = sample_voices(&dati.join("voci")).into_iter().filter(|v| v.problem.is_none()).map(|v| (v.name, v.choice));
    VOCI.iter().map(|v| (v.0.to_owned(), v.3.to_owned())).chain(mie).collect()
}

/// La voce che c'era prima di questa.
pub fn di_prima(dati: &Path) -> Option<String> {
    std::fs::read_to_string(dati.join("voce-prima")).ok().map(|v| letta(&v).0)
}

/// Salva la voce scelta, che vale anche alla prossima accensione, e tiene da parte quella che c'era.
pub fn segna(dati: &Path, adesso: &str, voce: &str, modello: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dati)?;
    if adesso != voce {
        std::fs::write(dati.join("voce-prima"), format!("{adesso} {modello}\n"))?;
    }
    std::fs::write(dati.join("voce-scelta"), format!("{voce} {modello}\n"))
}

/// La forma che Ultron prende con una voce: ognuna ha la sua, e le registrazioni ne hanno una per tutte.
pub fn aspetto(voce: &str) -> &'static str {
    if registrata(voce) { "registrata" } else { VOCI.iter().find(|v| v.3 == voce).map_or("enzo", |v| v.2) }
}

/// La voce chiesta a parole e la frase con cui presentarsi, oppure quello che manca per accontentarlo.
pub fn scegli(quale: &QualeVoce, adesso: &str, prima: Option<&str>, tutte: &[(String, String)]) -> Result<(String, String), String> {
    let mie: Vec<&(String, String)> = tutte.iter().filter(|(_, v)| registrata(v)).collect();
    let prima = prima.filter(|p| *p != adesso && (!registrata(p) || mie.iter().any(|(_, v)| v == p)));
    let nome = |voce: &str| tutte.iter().find(|(_, v)| v == voce).map(|(n, _)| n.as_str());
    if let QualeVoce::Senza(n) = quale && nome(adesso) != Some(n) {
        return Ok((adesso.to_owned(), "Non la sto usando.".into()));
    }
    let scelta = match quale {
        QualeVoce::Nome(n) => tutte.iter().rev().find(|(suo, _)| suo == n).map(|(_, v)| v.as_str()).ok_or("Quella voce non ce l'ho.")?,
        QualeVoce::Mia => match mie.as_slice() {
            [] => return Err("La tua voce non ce l'ho ancora. Apri il centro di controllo, premi Cambia voce e carica una tua registrazione.".into()),
            [una] => una.1.as_str(),
            _ if registrata(adesso) => adesso,
            _ => match prima.filter(|p| registrata(p)) {
                Some(p) => p,
                None => return Err(format!("Ne ho più di una: {}. Dimmi il nome.", mie.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", "))),
            },
        },
        QualeVoce::Tua if !registrata(adesso) => adesso,
        QualeVoce::Tua => prima.filter(|p| !registrata(p)).unwrap_or(voce::VOCE),
        QualeVoce::Partenza => voce::VOCE,
        QualeVoce::Prima | QualeVoce::Senza(_) => match prima {
            Some(p) => p,
            None if registrata(adesso) => voce::VOCE,
            None if mie.len() == 1 => mie[0].1.as_str(),
            None => return Err(format!("Dimmi quale: {}.", tutte.iter().filter(|(_, v)| v != adesso).map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", "))),
        },
    };
    let frase = if scelta == adesso {
        "È già la voce che senti.".to_owned()
    } else if registrata(scelta) && *quale == QualeVoce::Mia {
        "Eccomi. Adesso parlo con la tua voce.".to_owned()
    } else if registrata(adesso) && !registrata(scelta) {
        "Rieccomi, sono tornato io.".to_owned()
    } else {
        nome(scelta).map_or_else(|| "Fatto, ho cambiato voce.".to_owned(), |n| format!("Eccomi. Questa è la voce di {n}."))
    };
    Ok((scelta.to_owned(), frase))
}

/// Il nome da mostrare per la voce in uso.
pub fn come_si_chiama(voce: &str) -> Option<String> {
    match VoiceChoice::parse(voce) {
        Ok(VoiceChoice::Sample(nome)) => Some(nome),
        _ => VOCI.iter().find(|v| v.3 == voce).map(|v| v.0.to_owned()),
    }
}

/// L'ultimo valore scritto in `.env`, senza virgolette.
fn nel_file(env: &str, nome: &str) -> Option<String> {
    env.trim_start_matches('\u{feff}').lines().rev().find_map(|r| r.strip_prefix(nome)?.strip_prefix('=')).map(|v| v.trim().trim_matches(['"', '\'']).to_owned()).filter(|v| !v.is_empty())
}

/// Scrive una chiave in `.env` e lascia il resto com'è. Si riscrive lo stesso file: può essere un collegamento, e
/// ha già i permessi giusti.
fn nel_file_scrivi(env: &Path, nome: &str, valore: &str) -> std::io::Result<()> {
    let c_era = std::fs::read_to_string(env);
    let testo = c_era.as_deref().map_or_else(|_| std::fs::read_to_string(env.with_file_name(".env.example")).unwrap_or_default(), str::to_owned);
    let a_capo = if testo.contains("\r\n") { "\r\n" } else { "\n" };
    let mut righe: Vec<String> = testo.lines().map(str::to_owned).collect();
    let nuova = format!("{nome}={valore}");
    match righe.iter().rposition(|r| r.trim_start_matches('\u{feff}').strip_prefix(nome).is_some_and(|r| r.starts_with('='))) {
        Some(i) => righe[i] = nuova,
        None => righe.push(nuova),
    }
    let testo = righe.join(a_capo) + a_capo;
    if c_era.is_ok() {
        // Da adesso c'è dentro una chiave: lo legge solo chi lo possiede.
        #[cfg(unix)]
        std::fs::set_permissions(env, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        return std::fs::write(env, testo);
    }
    let mut file = sistema::privato(std::fs::OpenOptions::new().write(true).create_new(true)).open(env)?;
    std::io::Write::write_all(&mut file, testo.as_bytes())
}

/// Com'è andata con una chiave: va bene, va bene ma il conto è vuoto, oppure non si è potuto controllare.
enum Provata {
    Bene,
    SenzaCredito,
    Sbagliata,
    /// È giusta ma non ha il permesso di parlare.
    Stretta,
    /// Troppe richieste in poco tempo: della chiave non si sa ancora niente.
    Piena,
    Muto,
}

/// Il codice di una voce di Fish Audio dentro un link.
fn codice(testo: &str) -> Option<String> {
    testo.to_lowercase().split(|c: char| !c.is_ascii_hexdigit()).find(|p| p.len() == 32).map(str::to_owned)
}

impl Banco {
    fn cartella(&self) -> PathBuf {
        self.dati.join("voci")
    }

    fn in_uso(&self) -> (String, &'static str) {
        letta(&std::fs::read_to_string(self.dati.join("voce-scelta")).unwrap_or_default())
    }

    /// Nome di una voce di Fish Audio, e se è segnata come italiana. Vuoto quando non c'è o non si può usare.
    async fn su_fish(&self, voce: &str) -> Result<Option<(String, bool)>> {
        let chiave = self.chiave.read().clone();
        let r = self.rete.get(format!("{}/model/{voce}", self.fish)).bearer_auth(chiave).send().await?;
        if matches!(r.status().as_u16(), 400 | 404 | 422) {
            return Ok(None);
        }
        let d: Value = r.error_for_status()?.json().await?;
        let italiana = d["languages"].as_array().is_some_and(|l| l.iter().any(|l| l == "it"));
        Ok((d["type"] == "tts" && d["state"] == "trained").then(|| (d["title"].as_str().unwrap_or("Senza nome").to_owned(), italiana)))
    }

    /// Fa dire una parola a Fish Audio: il saldo lo leggono solo le chiavi con quel permesso, parlare serve a tutte.
    async fn prova_fish(&self, chiave: &str) -> Provata {
        let parola = self.rete.post(format!("{}/v1/tts", self.fish)).bearer_auth(chiave).header("model", MODELLI[0]).json(&json!({"text": "Ok.", "format": "mp3"}));
        match parola.send().await.map(|r| r.status().as_u16()) {
            Ok(200) => Provata::Bene,
            Ok(401) => Provata::Sbagliata,
            Ok(402) => Provata::SenzaCredito,
            Ok(403) => Provata::Stretta,
            Ok(429) => Provata::Piena,
            _ => Provata::Muto,
        }
    }

    /// La voce in uso, con il nome anche quando non è fra quelle della pagina.
    async fn quale(&self) -> Value {
        let (voce, modello) = self.in_uso();
        if let Some(n) = VOCI.iter().position(|v| v.3 == voce) {
            return json!({"scelta": n.to_string(), "nome": VOCI[n].0, "modello": modello});
        }
        if let Ok(VoiceChoice::Sample(nome)) = VoiceChoice::parse(&voce) {
            return json!({"scelta": voce, "nome": nome, "modello": modello});
        }
        let noto = self.nomi.lock().get(&voce).cloned();
        let nome = match noto {
            Some(nome) => nome,
            None => match self.su_fish(&voce).await {
                Ok(trovata) => self.nomi.lock().entry(voce).or_insert(trovata.map_or_else(|| "Senza nome".into(), |t| t.0)).clone(),
                Err(_) => "Una voce di Fish Audio".into(),
            },
        };
        json!({"scelta": null, "nome": nome, "modello": modello})
    }

    /// Il file con la prova di una voce, senza estensione. Una registrazione cambiata vuole una prova nuova.
    fn prova_di(&self, scelta: &str, modello: &str) -> Option<(String, String)> {
        if let Some(v) = scelta.parse().ok().and_then(|n: usize| VOCI.get(n)) {
            return Some((format!("{}-{modello}", v.2), v.3.to_owned()));
        }
        let Ok(VoiceChoice::Sample(nome)) = VoiceChoice::parse(scelta) else { return None };
        let mut dentro: Vec<PathBuf> = std::fs::read_dir(self.cartella().join(&nome)).ok()?.flatten().map(|f| f.path()).filter(|f| f.is_file()).collect();
        dentro.sort();
        let tutto: Vec<u8> = dentro.iter().filter_map(|f| std::fs::read(f).ok()).flatten().collect();
        Some((format!("mia-{:016x}-{modello}", buadive_core::fnv1a_64(&tutto)), scelta.to_owned()))
    }

    /// La registrazione di una voce. Se manca la fa Fish Audio.
    async fn prova(&self, scelta: &str, modello: &str) -> Result<Vec<u8>> {
        let (nome, voce) = self.prova_di(scelta, modello).context("questa voce non c'è")?;
        self.registra(nome, voce, modello, FRASE).await
    }

    /// Una frase letta da una voce, e tenuta con questo nome.
    async fn registra(&self, nome: String, voce: String, modello: &str, frase: &str) -> Result<Vec<u8>> {
        let cartella = self.dati.join("campioni");
        let _una = self.lettura.lock().await;
        for tipo in ["mp3", "wav"] {
            if let Ok(suono) = tokio::fs::read(cartella.join(format!("{nome}.{tipo}"))).await {
                return Ok(suono);
            }
        }
        let mut cfg = voce::impostazioni(&self.dati);
        (cfg.fish_api_key, cfg.fish_voice_ultron, cfg.fish_model) = (self.chiave.read().clone(), voce, modello.to_owned());
        let suono = FishSpeaker::new(SpeechFeedbackGuard::new(VoiceFeedbackMode::Conversational)).synthesize(&cfg, VoiceProfile::Ultron, frase).await?.audio;
        tokio::fs::create_dir_all(&cartella).await?;
        let (a_meta, intero) = (cartella.join(format!("{nome}.parte")), cartella.join(format!("{nome}.{}", if buadive_voice::is_mp3(&suono) { "mp3" } else { "wav" })));
        tokio::fs::write(&a_meta, &suono).await?;
        sistema::scambia(&a_meta, &intero)?;
        Ok(suono)
    }

    /// Mette la registrazione e le sue parole dove Ultron le cerca, e controlla che vadano bene.
    fn crea(&self, nuova: &Nuova) -> Result<String> {
        let nome = nuova.nome.split_whitespace().collect::<Vec<_>>().join(" ");
        let scelta = VoiceChoice::Sample(nome.clone()).to_string();
        VoiceChoice::parse(&scelta)?;
        ensure!(["mp3", "wav", "flac", "m4a", "opus"].contains(&nuova.tipo.as_str()), "La registrazione va bene in mp3, wav, flac, m4a oppure opus.");
        let audio = base64::engine::general_purpose::STANDARD.decode(&nuova.audio).context("La registrazione è arrivata rovinata. Riprova.")?;
        let cartella = self.cartella();
        std::fs::create_dir_all(&cartella)?;
        let sua = cartella.join(&nome);
        std::fs::create_dir(&sua).map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { anyhow::anyhow!("C'è già una voce che si chiama «{nome}». Scegli un altro nome.") } else { e.into() })?;
        let (suono, parole) = (sua.join(format!("campione.{}", nuova.tipo)), sua.join("testo.txt"));
        let esito = std::fs::write(&suono, audio).and_then(|()| std::fs::write(&parole, nuova.testo.trim())).map_err(anyhow::Error::from).and_then(|()| load_sample_voice(&cartella, &nome).map(|_| ()));
        if let Err(e) = esito {
            // Una voce che non si può usare non deve occupare il nome.
            let _ = (std::fs::remove_file(&suono), std::fs::remove_file(&parole), std::fs::remove_dir(&sua));
            return Err(e);
        }
        Ok(scelta)
    }
}

/// Solo la nostra pagina: un altro sito non fa partire una lettura che si paga e non cambia la voce.
fn della_pagina(porta: u16, metodo: &Method, testate: &HeaderMap) -> bool {
    let testata = |nome: &str| testate.get(nome).and_then(|v| v.to_str().ok()).unwrap_or_default();
    testata("host") == format!("127.0.0.1:{porta}") && !["cross-site", "same-site"].contains(&testata("sec-fetch-site"))
        && (metodo == Method::GET || testata("origin") == format!("http://127.0.0.1:{porta}"))
}

async fn nostra(State(b): Aperto, richiesta: Request, avanti: Next) -> Response {
    *b.ultima.lock() = Instant::now();
    let mut risposta = if della_pagina(b.porta, richiesta.method(), richiesta.headers()) { avanti.run(richiesta).await } else { errore(StatusCode::FORBIDDEN, "Questa richiesta non viene dalla pagina.") };
    risposta.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    risposta
}

async fn elenco(State(b): Aperto) -> Json<Value> {
    let di_fish = VOCI.iter().enumerate().map(|(n, (nome, tipo, ..))| json!({"nome": nome, "tipo": tipo, "scelta": n.to_string(), "aspetto": VOCI[n].2}));
    let cartella = b.cartella();
    let mie = tokio::task::spawn_blocking(move || sample_voices(&cartella)).await.unwrap_or_default();
    let mie = mie.into_iter().map(|v| json!({"nome": v.name, "tipo": v.problem.clone().unwrap_or_else(|| "Dalla tua registrazione".into()), "scelta": v.choice, "aspetto": "registrata", "rotta": v.problem.is_some()}));
    Json(json!({"voci": di_fish.chain(mie).collect::<Vec<_>>(), "adesso": b.quale().await}))
}

async fn ascolta(State(b): Aperto, Via((modello, scelta)): Via<(String, String)>) -> Response {
    let Some(modello) = MODELLI.into_iter().find(|m| *m == modello) else { return errore(StatusCode::NOT_FOUND, "Questo modello non c'è.") };
    suona(b.prova(&scelta, modello).await)
}

/// Il saluto con la voce in uso.
async fn saluto(State(b): Aperto) -> Response {
    let (voce, modello) = b.in_uso();
    let nome = format!("saluto-{:016x}", buadive_core::fnv1a_64(format!("{voce} {modello} {SALUTO}").as_bytes()));
    suona(b.registra(nome, voce, modello, SALUTO).await)
}

fn suona(esito: Result<Vec<u8>>) -> Response {
    match esito {
        Ok(suono) => ([(header::CONTENT_TYPE, if buadive_voice::is_mp3(&suono) { "audio/mpeg" } else { "audio/wav" })], suono).into_response(),
        Err(e) => errore(StatusCode::BAD_GATEWAY, e),
    }
}

/// Il modello, poi la voce: un numero della pagina, una registrazione o il link di una voce di Fish Audio.
async fn usa(State(b): Aperto, scritto: Bytes) -> Response {
    scegli_e_salva(b, scritto, true).await
}

/// Come `usa`, ma Ultron non si riavvia: durante la prima accensione è ancora spento.
async fn tieni(State(b): Aperto, scritto: Bytes) -> Response {
    scegli_e_salva(b, scritto, false).await
}

async fn scegli_e_salva(b: Arc<Banco>, scritto: Bytes, riavvia: bool) -> Response {
    let scritto = String::from_utf8_lossy(&scritto[..scritto.len().min(500)]).trim().to_owned();
    let (modello, scelta) = scritto.split_once(' ').unwrap_or((&scritto, ""));
    let Some(modello) = MODELLI.into_iter().find(|m| *m == modello) else { return errore(StatusCode::BAD_REQUEST, "Questo modello non c'è.") };
    let (voce, italiana) = if let Some(v) = scelta.parse().ok().and_then(|n: usize| VOCI.get(n)) {
        (v.3.to_owned(), true)
    } else if let Ok(VoiceChoice::Sample(nome)) = VoiceChoice::parse(scelta) {
        if let Err(e) = load_sample_voice(&b.cartella(), &nome) {
            return errore(StatusCode::BAD_REQUEST, e);
        }
        (scelta.to_owned(), true)
    } else {
        const NON_C_E: &str = "Non trovo una voce in quel link. Aprila su Fish Audio e copia l'indirizzo della sua pagina.";
        let Some(voce) = codice(scelta) else { return errore(StatusCode::BAD_REQUEST, NON_C_E) };
        match b.su_fish(&voce).await {
            Ok(Some((nome, italiana))) => {
                b.nomi.lock().insert(voce.clone(), nome);
                (voce, italiana)
            }
            Ok(None) => return errore(StatusCode::BAD_REQUEST, NON_C_E),
            Err(_) => return errore(StatusCode::BAD_GATEWAY, "Fish Audio non risponde. Controlla la connessione e riprova."),
        }
    };
    let Ok(_uno) = b.riavvio.try_lock() else { return errore(StatusCode::CONFLICT, "Ultron si sta già riavviando.") };
    if let Err(e) = segna(&b.dati, &b.in_uso().0, &voce, modello) {
        return errore(StatusCode::INTERNAL_SERVER_ERROR, format!("La scelta non si salva: {e}"));
    }
    let (dati, riaccendi) = (b.dati.clone(), b.riaccendi);
    let acceso = riavvia && tokio::task::spawn_blocking(move || riaccendi(&dati)).await.is_ok_and(|a| a == Acceso::Si);
    Json(json!({"acceso": acceso, "italiana": italiana, "adesso": b.quale().await})).into_response()
}

/// Quali chiavi ci sono, mai che cosa c'è scritto.
async fn chiavi(State(b): Aperto) -> Json<Value> {
    let env = std::fs::read_to_string(&b.env).unwrap_or_default();
    let acceso = tokio::task::spawn_blocking(sistema::acceso).await.unwrap_or(false);
    Json(json!({"fish": nel_file(&env, "FISH_AUDIO_API_KEY").is_some(), "google": nel_file(&env, "GEMINI_API_KEY").is_some(), "claude": nel_file(&env, "ULTRON_RIFLESSI").is_some_and(|v| v.eq_ignore_ascii_case("claude")), "aspetto": aspetto(&b.in_uso().0), "chiede": nel_file(&env, "ULTRON_CHIEDE").is_some_and(|v| crate::regia::vuol_dire_si(&v)), "acceso": acceso, "mac": cfg!(target_os = "macos")}))
}

/// Prova una chiave con il servizio che l'ha creata e la salva solo se la riconosce.
async fn chiave(State(b): Aperto, Via(quale): Via<String>, scritta: Bytes) -> Response {
    let chiave = String::from_utf8_lossy(&scritta[..scritta.len().min(500)]).trim().to_owned();
    let (nome, chi) = match quale.as_str() {
        "fish" => ("FISH_AUDIO_API_KEY", "Fish Audio"),
        "google" => ("GEMINI_API_KEY", "Google"),
        _ => return errore(StatusCode::NOT_FOUND, "Questa chiave non serve a Ultron."),
    };
    if chiave.len() < 16 || !chiave.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        return errore(StatusCode::BAD_REQUEST, "Questa non sembra una chiave. Copiala di nuovo, per intero.");
    }
    let provata = if quale == "fish" {
        b.prova_fish(&chiave).await
    } else {
        match crate::decisione::prova(&b.rete, &chiave).await {
            Ok(()) => Provata::Bene,
            Err("credito") => Provata::SenzaCredito,
            Err("chiave") => Provata::Sbagliata,
            Err("piena") => Provata::Piena,
            Err(_) => Provata::Muto,
        }
    };
    let credito = match provata {
        Provata::Bene => true,
        Provata::SenzaCredito => false,
        Provata::Sbagliata => return errore(StatusCode::BAD_REQUEST, format!("{chi} non riconosce questa chiave. Copiala di nuovo, per intero.")),
        Provata::Stretta => return errore(StatusCode::BAD_REQUEST, format!("{chi} riconosce la chiave, ma non le lascia leggere un testo. Creane una con tutti i permessi.")),
        Provata::Piena => return errore(StatusCode::TOO_MANY_REQUESTS, format!("{chi} ha troppe richieste in questo momento. Riprova fra un minuto.")),
        Provata::Muto => return errore(StatusCode::BAD_GATEWAY, format!("{chi} non risponde, quindi non l'ho salvata. Controlla la connessione e riprova.")),
    };
    if let Err(e) = nel_file_scrivi(&b.env, nome, &chiave) {
        return errore(StatusCode::INTERNAL_SERVER_ERROR, format!("La chiave non si salva: {e}"));
    }
    if quale == "fish" {
        *b.chiave.write() = chiave;
    } else if let Err(e) = riflessi_nel_file(&b.env, false) {
        return errore(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(json!({"credito": credito})).into_response()
}

/// I permessi che macOS dà al Terminale, da cui parte Ultron. Su Windows c'è solo il microfono, e da qui non si
/// può sapere se è acceso.
pub fn permessi() -> Value {
    let p = Native.permissions();
    json!({"accessibility": p.accessibility, "capture": p.capture, "monitor": p.monitor_allowed, "microphone": p.microphone})
}

async fn quali_permessi() -> Response {
    let letti = async {
        let uscita = sistema::nascosto(tokio::process::Command::new(std::env::current_exe()?).arg(PERMESSI)).output().await?;
        anyhow::Ok(serde_json::from_slice::<Value>(&uscita.stdout)?)
    };
    letti.await.map_or_else(|e| errore(StatusCode::INTERNAL_SERVER_ERROR, e), |v| Json(v).into_response())
}

/// Chiede un permesso a macOS e apre la schermata dove si dà.
async fn chiedi_permesso(Via(quale): Via<String>) -> Response {
    match tokio::task::spawn_blocking(move || Native.permissions_page(&quale)).await {
        Ok(Ok(())) => Json(json!({})).into_response(),
        _ => errore(StatusCode::BAD_REQUEST, "Quella schermata non si apre."),
    }
}

/// Chi sceglie dove cliccare. La chiave di Google resta nel file: così si può tornare indietro.
fn riflessi_nel_file(env: &Path, claude: bool) -> std::io::Result<()> {
    let adesso = std::fs::read_to_string(env).unwrap_or_default();
    if nel_file(&adesso, "ULTRON_RIFLESSI").is_some_and(|v| v.eq_ignore_ascii_case("claude")) == claude {
        return Ok(());
    }
    nel_file_scrivi(env, "ULTRON_RIFLESSI", if claude { "claude" } else { "" })
}

async fn riflessi(State(b): Aperto, scelta: String) -> Response {
    match riflessi_nel_file(&b.env, scelta == "claude") {
        Ok(()) => Json(json!({})).into_response(),
        Err(e) => errore(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// Se Ultron deve chiedere «sì o no» prima dei passi delicati. Vale dalla prossima accensione.
async fn chiede(State(b): Aperto, scelta: String) -> Response {
    let si = scelta == "si";
    let env = std::fs::read_to_string(&b.env).unwrap_or_default();
    if si == nel_file(&env, "ULTRON_CHIEDE").is_some_and(|v| crate::regia::vuol_dire_si(&v)) {
        return Json(json!({})).into_response();
    }
    match nel_file_scrivi(&b.env, "ULTRON_CHIEDE", if si { "1" } else { "" }) {
        Ok(()) => Json(json!({})).into_response(),
        Err(e) => errore(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// La finestra della prima accensione ha finito.
async fn chiudi(State(b): Aperto) -> Json<Value> {
    (b.chiudi)();
    Json(json!({}))
}

/// Le pagine dove si creano le chiavi, nel browser di tutti i giorni.
async fn apri(Via(quale): Via<String>) -> Response {
    let pagina = match quale.as_str() {
        "fish" => "https://fish.audio/app/api-keys/",
        "google" => "https://aistudio.google.com/apikey",
        _ => return errore(StatusCode::NOT_FOUND, "Questa pagina non c'è."),
    };
    match sistema::apri_nel_browser(pagina.as_ref()) {
        Ok(()) => Json(json!({})).into_response(),
        Err(e) => errore(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

async fn accendi(State(b): Aperto) -> Response {
    if b.chiave.read().is_empty() {
        return errore(StatusCode::BAD_REQUEST, "Prima serve la chiave di Fish Audio.");
    }
    let Ok(_uno) = b.riavvio.try_lock() else { return errore(StatusCode::CONFLICT, "Ultron si sta già accendendo.") };
    let (dati, riaccendi) = (b.dati.clone(), b.riaccendi);
    match tokio::task::spawn_blocking(move || riaccendi(&dati)).await.unwrap_or(Acceso::No) {
        Acceso::Si => Json(json!({"acceso": true})).into_response(),
        Acceso::Parte => Json(json!({"acceso": false, "parte": true})).into_response(),
        Acceso::Resta => errore(StatusCode::CONFLICT, "L'Ultron che era già acceso non si è chiuso. Apri il suo centro di controllo, premi Esci e riprova."),
        Acceso::No => errore(StatusCode::BAD_GATEWAY, "Non sono partito. Prova da «Avvia Ultron»: lì c'è scritto il motivo."),
    }
}

#[derive(Deserialize)]
struct Nuova {
    nome: String,
    testo: String,
    /// L'estensione del file.
    tipo: String,
    audio: String,
}

async fn crea(State(b): Aperto, Json(nuova): Json<Nuova>) -> Response {
    match tokio::task::spawn_blocking(move || b.crea(&nuova)).await {
        Ok(Ok(scelta)) => Json(json!({"scelta": scelta})).into_response(),
        Ok(Err(e)) => errore(StatusCode::BAD_REQUEST, e),
        Err(e) => errore(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

fn strade(banco: Arc<Banco>) -> Router {
    Router::new()
        .route("/", get(|| async { Html(include_str!("../voci/pagina.html")) }))
        .route("/avvio", get(|| async { Html(include_str!("../voci/avvio.html")) }))
        .route("/chiavi", get(chiavi))
        .route("/chiavi/{quale}", post(chiave))
        .route("/accendi", post(accendi))
        .route("/apri/{quale}", post(apri))
        .route("/permessi", get(quali_permessi))
        .route("/permessi/{quale}", post(chiedi_permesso))
        .route("/tieni", post(tieni))
        .route("/saluto", get(saluto))
        .route("/chiede", post(chiede))
        .route("/riflessi", post(riflessi))
        .route("/forme.js", get(|| async { ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], include_str!("../ui/forme.js")) }))
        .route("/chiudi", post(chiudi))
        .route("/voci", get(elenco))
        .route("/audio/{modello}/{scelta}", get(ascolta))
        .route("/usa", post(usa))
        .route("/crea", post(crea))
        .fallback(|| async { errore(StatusCode::NOT_FOUND, "Qui non c'è niente.") })
        // Sei mega di registrazione diventano otto quando viaggiano come testo.
        .layer(DefaultBodyLimit::max(9 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(Arc::clone(&banco), nostra))
        .with_state(banco)
}

fn aspetta(quanto: Duration, fatto: impl Fn() -> bool) -> bool {
    let da = Instant::now();
    while da.elapsed() < quanto {
        if fatto() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}

/// Un avvio si riconosce dal nome: sta nella cartella di Ultron, comincia con «Avvia» e non porta altrove.
fn e_un_avvio(nome: &str) -> bool {
    nome.starts_with("Avvia ") && nome.ends_with(sistema::AVVIO) && !nome.contains(['/', '\\', ':'])
}

/// Spegne Ultron e lo riaccende com'era acceso prima. Le impostazioni si rileggono da `.env`.
fn riaccendi(dati: &Path) -> Acceso {
    sistema::spegni();
    if !aspetta(Duration::from_secs(8), || !sistema::acceso()) {
        return Acceso::Resta;
    }
    let da = SystemTime::now();
    let segnato = std::fs::read_to_string(dati.join("avvio")).unwrap_or_default();
    let segnato = segnato.trim_start_matches('\u{feff}').trim();
    let nome = if e_un_avvio(segnato) && sistema::radice().join(segnato).is_file() { segnato.to_owned() } else { format!("Avvia Ultron{}", sistema::AVVIO) };
    let mut avvio = sistema::avvio(&nome);
    for (nome, _) in std::env::vars_os() {
        if nome.to_string_lossy().starts_with("ULTRON_") || nome == "FISH_AUDIO_API_KEY" || nome == "GEMINI_API_KEY" {
            avvio.env_remove(nome);
        }
    }
    let niente = std::process::Stdio::null;
    let partito = avvio.stdin(niente()).stdout(niente()).stderr(niente()).status().is_ok_and(|s| s.success());
    let registro = dati.join("ultron.log");
    let pronto = partito && aspetta(Duration::from_secs(60), || {
        std::fs::metadata(&registro).and_then(|m| m.modified()).is_ok_and(|quando| quando > da) && std::fs::read(&registro).is_ok_and(|r| String::from_utf8_lossy(&r).contains("Pronto. Permessi"))
    });
    if pronto { Acceso::Si } else if sistema::acceso() { Acceso::Parte } else { Acceso::No }
}

/// Apre la pagina delle voci nel browser e risponde finché serve.
pub async fn servi(porta: Option<u16>) -> Result<()> {
    let indirizzo = format!("http://127.0.0.1:{}/", porta.unwrap_or(PORTA));
    let ascolto = tokio::net::TcpListener::bind(("127.0.0.1", porta.unwrap_or(PORTA))).await;
    if porta.is_none() {
        // Se la porta è occupata la pagina è già aperta: basta tornarci.
        sistema::apri_nel_browser(indirizzo.as_ref())?;
    }
    let Ok(ascolto) = ascolto else { return Ok(()) };
    rispondi(ascolto, || {}).await
}

/// Una porta tutta sua per la finestra della prima accensione: a quella di sempre può rispondere la pagina di un
/// altro Ultron, che scriverebbe le chiavi nella sua cartella.
pub async fn porta(quale: Option<u16>) -> Result<tokio::net::TcpListener> {
    Ok(tokio::net::TcpListener::bind(("127.0.0.1", quale.unwrap_or(0))).await?)
}

/// `chiudi` chiude la finestra, quando ce n'è una.
pub async fn rispondi(ascolto: tokio::net::TcpListener, chiudi: impl Fn() + Send + Sync + 'static) -> Result<()> {
    let file = sistema::radice().join(".env");
    let env = std::fs::read_to_string(&file).unwrap_or_default();
    let banco = Arc::new(Banco {
        dati: sistema::dati(),
        porta: ascolto.local_addr()?.port(),
        chiave: parking_lot::RwLock::new(nel_file(&env, "FISH_AUDIO_API_KEY").or_else(|| std::env::var("FISH_AUDIO_API_KEY").ok()).unwrap_or_default()),
        env: file,
        fish: "https://api.fish.audio".into(),
        rete: reqwest::Client::builder().timeout(Duration::from_secs(10)).build()?,
        nomi: Default::default(),
        lettura: Mutex::default(),
        riavvio: Mutex::default(),
        ultima: parking_lot::Mutex::new(Instant::now()),
        riaccendi,
        chiudi: Box::new(chiudi),
    });
    let fermo = {
        let b = Arc::clone(&banco);
        async move {
            while b.ultima.lock().elapsed() < FERMA || b.riavvio.try_lock().is_err() {
                tokio::time::sleep(Duration::from_secs(20)).await;
            }
        }
    };
    axum::serve(ascolto, strade(banco)).with_graceful_shutdown(fermo).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_voce_chiesta_a_parole_e_quella_giusta() {
        let (stefano, enzo) = (VOCI[0].3, voce::VOCE);
        let voce_di = |n: &str| (n.to_owned(), format!("campione:{n}"));
        let nostre: Vec<(String, String)> = VOCI.iter().map(|v| (v.0.to_owned(), v.3.to_owned())).collect();
        let (una, due) = ([nostre.clone(), vec![voce_di("Anna")]].concat(), [nostre.clone(), vec![voce_di("Anna"), voce_di("Prova")]].concat());
        let nome = |n: &str| QualeVoce::Nome(n.to_owned());
        for (quale, adesso, prima, tutte, scelta) in [
            (QualeVoce::Mia, enzo, None, &una, Some("campione:Anna")), (QualeVoce::Mia, enzo, None, &nostre, None), (QualeVoce::Mia, enzo, None, &due, None), (QualeVoce::Mia, enzo, Some("campione:Prova"), &due, Some("campione:Prova")),
            (QualeVoce::Tua, "campione:Anna", None, &una, Some(enzo)), (QualeVoce::Tua, "campione:Anna", Some(stefano), &una, Some(stefano)), (QualeVoce::Tua, stefano, Some(enzo), &una, Some(stefano)),
            (QualeVoce::Partenza, stefano, None, &una, Some(enzo)), (QualeVoce::Partenza, "campione:Anna", Some(stefano), &una, Some(enzo)),
            (QualeVoce::Senza("Stefano".into()), stefano, Some(enzo), &una, Some(enzo)), (QualeVoce::Senza("Stefano".into()), enzo, Some(stefano), &una, Some(enzo)),
            (QualeVoce::Prima, enzo, Some("campione:Anna"), &una, Some("campione:Anna")), (QualeVoce::Prima, "campione:Anna", None, &una, Some(enzo)), (QualeVoce::Prima, enzo, None, &una, Some("campione:Anna")), (QualeVoce::Prima, enzo, None, &nostre, None),
            // Una registrazione tolta nel frattempo non si può più usare.
            (QualeVoce::Prima, enzo, Some("campione:Tolta"), &una, Some("campione:Anna")),
            (nome("Stefano"), enzo, None, &una, Some(stefano)), (nome("Anna"), enzo, None, &una, Some("campione:Anna")), (nome("Nessuno"), enzo, None, &una, None),
        ] {
            let esito = scegli(&quale, adesso, prima, tutte);
            assert_eq!(esito.as_ref().ok().map(|(v, _)| v.as_str()), scelta, "{quale:?} da {adesso}");
        }
        let detta = |quale, adesso| scegli(&quale, adesso, None, &una).unwrap().1;
        assert_eq!((detta(QualeVoce::Mia, enzo).as_str(), detta(QualeVoce::Tua, "campione:Anna").as_str(), detta(QualeVoce::Tua, enzo).as_str()), ("Eccomi. Adesso parlo con la tua voce.", "Rieccomi, sono tornato io.", "È già la voce che senti."));
        let dati = std::env::temp_dir().join(format!("ultron-voce-prima-{}", std::process::id()));
        segna(&dati, enzo, "campione:Anna Rossi", "s3-pro").unwrap();
        assert_eq!((letta(&std::fs::read_to_string(dati.join("voce-scelta")).unwrap()).0, di_prima(&dati)), ("campione:Anna Rossi".into(), Some(enzo.to_owned())));
        segna(&dati, "campione:Anna Rossi", "campione:Anna Rossi", "drama-3").unwrap();
        assert_eq!(di_prima(&dati).as_deref(), Some(enzo), "cambiare solo il modello non cambia la voce di prima");
        let _ = std::fs::remove_dir_all(&dati);
    }

    #[test]
    fn la_scelta_si_rilegge() {
        for (scritta, voce, modello) in [
            ("c2733ece161747cc97af3c90e3c84673 drama-3\n", VOCI[0].3, "drama-3"), ("", voce::VOCE, "s3-pro"), ("campione:la mia voce s3-pro", "campione:la mia voce", "s3-pro"), ("campione:la mia voce", "campione:la mia voce", "s3-pro"),
            (VOCI[2].3, VOCI[2].3, "s3-pro"),
        ] {
            assert_eq!(letta(scritta), (voce.to_owned(), modello), "{scritta}");
        }
        assert_eq!(nel_file("\u{feff}FISH_AUDIO_API_KEY=\nA=1\r\nFISH_AUDIO_API_KEY= \"abc\" \r\n", "FISH_AUDIO_API_KEY").as_deref(), Some("abc"));
        assert_eq!(nel_file("FISH_AUDIO_API_KEY=\n", "FISH_AUDIO_API_KEY"), None);
        assert_eq!(codice("https://fish.audio/it/m/C2733ECE161747cc97af3c90e3c84673/?x=1").as_deref(), Some(VOCI[0].3));
        assert_eq!((codice("https://fish.audio/"), codice(&format!("{}ab", VOCI[0].3))), (None, None));
        let avvio = |n: &str| e_un_avvio(&format!("{n}{}", sistema::AVVIO));
        assert!(avvio("Avvia Ultron") && avvio("Avvia per il video") && !avvio("../Avvia x") && !avvio("Avvia ../x") && !avvio("Spegni") && !e_un_avvio("Avvia Ultron.txt"));
    }

    /// Fish Audio finto: riconosce tre chiavi. Una ha il conto vuoto e una non può parlare.
    async fn finto_fish() -> String {
        let ascolto = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let qui = format!("http://{}", ascolto.local_addr().unwrap());
        let parla = |testate: HeaderMap| async move {
            match testate["authorization"].to_str().unwrap() {
                "Bearer chiave-buona-123456" => StatusCode::OK,
                "Bearer chiave-vuota-123456" => StatusCode::PAYMENT_REQUIRED,
                "Bearer chiave-stretta-123456" => StatusCode::FORBIDDEN,
                "Bearer chiave-rotta-123456" => StatusCode::INTERNAL_SERVER_ERROR,
                _ => StatusCode::UNAUTHORIZED,
            }
        };
        tokio::spawn(axum::serve(ascolto, Router::new().route("/v1/tts", post(parla))).into_future());
        qui
    }

    #[tokio::test]
    async fn le_chiavi_si_salvano_solo_se_vanno_bene() {
        let (qui, dati, banco) = aperta("chiavi").await;
        std::fs::create_dir_all(&dati).unwrap();
        std::fs::write(dati.join(".env.example"), "# La voce\nFISH_AUDIO_API_KEY=\n\nGEMINI_API_KEY=\nULTRON_POSTA=gmail\n").unwrap();
        let rete = reqwest::Client::new();
        let manda = |via: &str, corpo: &str| rete.post(format!("{qui}{via}")).header("Origin", &qui).body(corpo.to_owned()).send();
        assert_eq!(manda("/accendi", "").await.unwrap().status().as_u16(), 400, "senza chiave non si accende");
        for (chiave, codice) in [("chiave-sbagliata-1", 400), ("corta", 400), ("chiave-buona-123456\nULTRON_CHIEDE=0", 400), ("chiave-stretta-123456", 400), ("chiave-rotta-123456", 502)] {
            assert_eq!(manda("/chiavi/fish", chiave).await.unwrap().status().as_u16(), codice, "{chiave}");
        }
        assert!(!dati.join(".env").exists(), "una chiave che non va bene non si scrive");
        assert_eq!(rete.post(format!("{qui}/chiavi/fish")).header("Origin", "https://esempio.net").body("chiave-buona-123456").send().await.unwrap().status().as_u16(), 403);
        assert_eq!(manda("/chiavi/altra", "chiave-buona-123456").await.unwrap().status().as_u16(), 404);
        for (chiave, credito) in [(" chiave-vuota-123456\n", false), ("chiave-buona-123456", true)] {
            assert_eq!(manda("/chiavi/fish", chiave).await.unwrap().json::<Value>().await.unwrap(), json!({"credito": credito}));
        }
        assert_eq!(std::fs::read_to_string(dati.join(".env")).unwrap(), "# La voce\nFISH_AUDIO_API_KEY=chiave-buona-123456\n\nGEMINI_API_KEY=\nULTRON_POSTA=gmail\n");
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(dati.join(".env")).unwrap().permissions()) & 0o777, 0o600);
        assert_eq!(*banco.chiave.read(), "chiave-buona-123456");
        let letto = rete.get(format!("{qui}/chiavi")).send().await.unwrap().text().await.unwrap();
        assert!(letto.contains("\"fish\":true") && letto.contains("\"google\":false") && !letto.contains("chiave-buona"), "{letto}");
        assert_eq!(manda("/accendi", "").await.unwrap().json::<Value>().await.unwrap(), json!({"acceso": true}));
        for (scelta, riga) in [("no", false), ("si", true), ("si", true), ("no", false)] {
            assert_eq!(manda("/chiede", scelta).await.unwrap().status().as_u16(), 200);
            assert_eq!(std::fs::read_to_string(dati.join(".env")).unwrap().contains("ULTRON_CHIEDE=1"), riga, "{scelta}");
        }
        // Claude si sceglie anche con la chiave di Google già scritta, e la chiave resta.
        let righe = || std::fs::read_to_string(dati.join(".env")).unwrap();
        assert_eq!(manda("/riflessi", "claude").await.unwrap().status().as_u16(), 200);
        nel_file_scrivi(&dati.join(".env"), "GEMINI_API_KEY", "chiave-di-google-1").unwrap();
        for (scelta, di_claude) in [("claude", true), ("claude", true), ("google", false), ("claude", true)] {
            assert_eq!(manda("/riflessi", scelta).await.unwrap().status().as_u16(), 200);
            assert_eq!((righe().contains("ULTRON_RIFLESSI=claude"), righe().contains("GEMINI_API_KEY=chiave-di-google-1")), (di_claude, true), "{scelta}");
        }
        let forme = rete.get(format!("{qui}/forme.js")).send().await.unwrap();
        assert!(forme.headers()["content-type"].to_str().unwrap().starts_with("text/javascript"));
        let forme = forme.text().await.unwrap();
        for v in VOCI.iter().map(|v| v.2).chain(["registrata"]) {
            assert!(forme.contains(&format!("  {v}(")), "{v} non ha una forma");
        }
        assert_eq!((aspetto(VOCI[3].3), aspetto("campione:Anna"), aspetto("di un altro")), ("darko", "registrata", "enzo"));
        // Con gli a capo di Windows e una riga doppia vale l'ultima, e si cambia quella.
        std::fs::write(dati.join(".env"), "GEMINI_API_KEY=uno\r\nA=1\r\nGEMINI_API_KEY=due\r\n").unwrap();
        nel_file_scrivi(&dati.join(".env"), "GEMINI_API_KEY", "tre").unwrap();
        assert_eq!(std::fs::read_to_string(dati.join(".env")).unwrap(), "GEMINI_API_KEY=uno\r\nA=1\r\nGEMINI_API_KEY=tre\r\n");
        std::fs::remove_dir_all(&dati).unwrap();
    }

    async fn aperta(nome: &str) -> (String, PathBuf, Arc<Banco>) {
        let dati = std::env::temp_dir().join(format!("ultron-voci-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dati);
        let ascolto = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let porta = ascolto.local_addr().unwrap().port();
        let banco = Arc::new(Banco {
            dati: dati.clone(), porta, chiave: Default::default(), env: dati.join(".env"), fish: finto_fish().await, rete: reqwest::Client::new(), nomi: Default::default(), lettura: Mutex::default(), riavvio: Mutex::default(),
            ultima: parking_lot::Mutex::new(Instant::now()), riaccendi: |_| Acceso::Si, chiudi: Box::new(|| {}),
        });
        tokio::spawn(axum::serve(ascolto, strade(Arc::clone(&banco))).into_future());
        (format!("http://127.0.0.1:{porta}"), dati, banco)
    }

    #[tokio::test]
    async fn la_voce_nasce_da_una_registrazione_e_si_sceglie() {
        let (qui, dati, banco) = aperta("crea").await;
        let rete = reqwest::Client::new();
        let manda = |via: &str, corpo: String| rete.post(format!("{qui}{via}")).header("Origin", &qui).header("Content-Type", "application/json").body(corpo).send();
        // Un mp3 finto ma riconoscibile.
        let mp3 = base64::engine::general_purpose::STANDARD.encode([&[0xFF, 0xFB, 0x90, 0x00][..], &[0; 400]].concat());
        let nuova = |nome: &str, testo: &str, audio: &str| json!({"nome": nome, "testo": testo, "tipo": "mp3", "audio": audio}).to_string();
        let r = manda("/crea", nuova(" La mia  voce ", "Ciao, sono io.", &mp3)).await.unwrap();
        assert_eq!((r.status().as_u16(), r.json::<Value>().await.unwrap()["scelta"].clone()), (200, json!("campione:La mia voce")));
        for (nome, testo, audio, perche) in [("La mia voce", "Ciao", mp3.as_str(), "già"), ("../fuori", "Ciao", &mp3, "nome"), ("Muta", "", &mp3, "testo"), ("Rotta", "Ciao", "Y2lhbw==", "registrazione")] {
            let r = manda("/crea", nuova(nome, testo, audio)).await.unwrap();
            assert_eq!(r.status().as_u16(), 400, "{nome}");
            let detto = r.json::<Value>().await.unwrap()["errore"].as_str().unwrap().to_owned();
            assert!(detto.contains(perche), "{nome}: {detto}");
        }
        assert_eq!(std::fs::read_dir(dati.join("voci")).unwrap().count(), 1, "quelle che non vanno bene non restano");
        let r: Value = manda("/usa", "drama-3 campione:La mia voce".into()).await.unwrap().json().await.unwrap();
        assert_eq!(r["adesso"], json!({"scelta": "campione:La mia voce", "nome": "La mia voce", "modello": "drama-3"}));
        assert_eq!(banco.in_uso(), ("campione:La mia voce".into(), "drama-3"));
        let r: Value = rete.get(format!("{qui}/voci")).send().await.unwrap().json().await.unwrap();
        assert_eq!((r["voci"].as_array().unwrap().len(), r["voci"][6]["rotta"].clone()), (7, json!(false)));
        // La prova già fatta si riascolta senza chiederla di nuovo.
        let (file, _) = banco.prova_di("campione:La mia voce", "s3-pro").unwrap();
        std::fs::create_dir_all(dati.join("campioni")).unwrap();
        std::fs::write(dati.join("campioni").join(format!("{file}.wav")), b"RIFF").unwrap();
        let r = rete.get(format!("{qui}/audio/s3-pro/campione:La%20mia%20voce")).send().await.unwrap();
        assert_eq!((r.status().as_u16(), r.headers()["content-type"].to_str().unwrap().to_owned(), r.bytes().await.unwrap().as_ref()), (200, "audio/wav".into(), &b"RIFF"[..]));
        std::fs::remove_dir_all(&dati).unwrap();
    }

    #[tokio::test]
    async fn un_altro_sito_non_cambia_niente() {
        let (qui, dati, _) = aperta("fuori").await;
        let rete = reqwest::Client::new();
        let codice = |r: reqwest::Response| r.status().as_u16();
        assert_eq!(codice(rete.get(&qui).send().await.unwrap()), 200);
        assert_eq!(codice(rete.get(&qui).header("Host", "esempio.net").send().await.unwrap()), 403);
        assert_eq!(codice(rete.get(format!("{qui}/audio/s3-pro/0")).header("Sec-Fetch-Site", "cross-site").send().await.unwrap()), 403);
        for origine in [None, Some("https://esempio.net"), Some("null")] {
            let r = rete.post(format!("{qui}/usa")).body("s3-pro 0");
            assert_eq!(codice(if let Some(o) = origine { r.header("Origin", o) } else { r }.send().await.unwrap()), 403);
        }
        assert!(!dati.join("voce-scelta").exists());
        let r = rete.post(format!("{qui}/usa")).header("Origin", &qui).body("s3-pro https://fish.audio/").send().await.unwrap();
        assert_eq!(codice(r), 400);
        let _ = std::fs::remove_dir_all(&dati);
    }
}
