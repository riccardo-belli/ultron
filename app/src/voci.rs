//! La pagina per scegliere la voce. Gira solo su questo computer: scrive la scelta e riaccende Ultron. Il
//! primo ascolto di una voce la fa leggere a Fish Audio con la chiave dell'utente, poi la registrazione resta
//! nella cartella dei dati.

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
const PORTA: u16 = 8794;
/// Dopo mezz'ora senza richieste si chiude da sola.
const FERMA: Duration = Duration::from_secs(30 * 60);
const MODELLI: [&str; 2] = [FISH_MODEL_PRO, FISH_MODEL_DRAMA];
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

struct Banco {
    dati: PathBuf,
    porta: u16,
    chiave: String,
    rete: reqwest::Client,
    /// I nomi già chiesti a Fish Audio.
    nomi: parking_lot::Mutex<HashMap<String, String>>,
    /// Una lettura alla volta: due insieme della stessa voce si pagherebbero due volte.
    lettura: Mutex<()>,
    riavvio: Mutex<()>,
    ultima: parking_lot::Mutex<Instant>,
    /// Spegne e riaccende Ultron. Vero quando è di nuovo pronto.
    riaccendi: fn(&Path) -> bool,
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

/// L'ultimo valore scritto in `.env`, senza virgolette.
fn nel_file(env: &str, nome: &str) -> Option<String> {
    env.trim_start_matches('\u{feff}').lines().rev().find_map(|r| r.strip_prefix(nome)?.strip_prefix('=')).map(|v| v.trim().trim_matches(['"', '\'']).to_owned()).filter(|v| !v.is_empty())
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
        let r = self.rete.get(format!("https://api.fish.audio/model/{voce}")).bearer_auth(&self.chiave).send().await?;
        if matches!(r.status().as_u16(), 400 | 404 | 422) {
            return Ok(None);
        }
        let d: Value = r.error_for_status()?.json().await?;
        let italiana = d["languages"].as_array().is_some_and(|l| l.iter().any(|l| l == "it"));
        Ok((d["type"] == "tts" && d["state"] == "trained").then(|| (d["title"].as_str().unwrap_or("Senza nome").to_owned(), italiana)))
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
        let cartella = self.dati.join("campioni");
        let _una = self.lettura.lock().await;
        for tipo in ["mp3", "wav"] {
            if let Ok(suono) = tokio::fs::read(cartella.join(format!("{nome}.{tipo}"))).await {
                return Ok(suono);
            }
        }
        let mut cfg = voce::impostazioni(&self.dati);
        (cfg.fish_api_key, cfg.fish_voice_ultron, cfg.fish_model) = (self.chiave.clone(), voce, modello.to_owned());
        let suono = FishSpeaker::new(SpeechFeedbackGuard::new(VoiceFeedbackMode::Conversational)).synthesize(&cfg, VoiceProfile::Ultron, FRASE).await?.audio;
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
    let di_fish = VOCI.iter().enumerate().map(|(n, (nome, tipo, ..))| json!({"nome": nome, "tipo": tipo, "scelta": n.to_string()}));
    let cartella = b.cartella();
    let mie = tokio::task::spawn_blocking(move || sample_voices(&cartella)).await.unwrap_or_default();
    let mie = mie.into_iter().map(|v| json!({"nome": v.name, "tipo": v.problem.clone().unwrap_or_else(|| "Dalla tua registrazione".into()), "scelta": v.choice, "rotta": v.problem.is_some()}));
    Json(json!({"voci": di_fish.chain(mie).collect::<Vec<_>>(), "adesso": b.quale().await}))
}

async fn ascolta(State(b): Aperto, Via((modello, scelta)): Via<(String, String)>) -> Response {
    let Some(modello) = MODELLI.into_iter().find(|m| *m == modello) else { return errore(StatusCode::NOT_FOUND, "Questo modello non c'è.") };
    match b.prova(&scelta, modello).await {
        Ok(suono) => ([(header::CONTENT_TYPE, if buadive_voice::is_mp3(&suono) { "audio/mpeg" } else { "audio/wav" })], suono).into_response(),
        Err(e) => errore(StatusCode::BAD_GATEWAY, e),
    }
}

/// Il modello, poi la voce: un numero della pagina, una registrazione o il link di una voce di Fish Audio.
async fn usa(State(b): Aperto, scritto: Bytes) -> Response {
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
            Err(_) => return errore(StatusCode::BAD_GATEWAY, "Fish Audio non risponde. Controlla la connessione e la chiave nel file .env."),
        }
    };
    let Ok(_uno) = b.riavvio.try_lock() else { return errore(StatusCode::CONFLICT, "Ultron si sta già riavviando.") };
    if let Err(e) = std::fs::create_dir_all(&b.dati).and_then(|()| std::fs::write(b.dati.join("voce-scelta"), format!("{voce} {modello}\n"))) {
        return errore(StatusCode::INTERNAL_SERVER_ERROR, format!("La scelta non si salva: {e}"));
    }
    let (dati, riaccendi) = (b.dati.clone(), b.riaccendi);
    let acceso = tokio::task::spawn_blocking(move || riaccendi(&dati)).await.unwrap_or(false);
    Json(json!({"acceso": acceso, "italiana": italiana, "adesso": b.quale().await})).into_response()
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
fn riaccendi(dati: &Path) -> bool {
    sistema::spegni();
    if !aspetta(Duration::from_secs(8), || !sistema::acceso()) {
        return false;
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
    partito && aspetta(Duration::from_secs(60), || {
        std::fs::metadata(&registro).and_then(|m| m.modified()).is_ok_and(|quando| quando > da) && std::fs::read(&registro).is_ok_and(|r| String::from_utf8_lossy(&r).contains("Pronto. Permessi"))
    })
}

/// Apre la pagina e risponde finché serve.
pub async fn servi(porta: Option<u16>) -> Result<()> {
    let indirizzo = format!("http://127.0.0.1:{}/", porta.unwrap_or(PORTA));
    let ascolto = tokio::net::TcpListener::bind(("127.0.0.1", porta.unwrap_or(PORTA))).await;
    if porta.is_none() {
        // Se la porta è occupata la pagina è già aperta: basta tornarci.
        sistema::apri_nel_browser(indirizzo.as_ref())?;
    }
    let Ok(ascolto) = ascolto else { return Ok(()) };
    let env = std::fs::read_to_string(sistema::radice().join(".env")).unwrap_or_default();
    let banco = Arc::new(Banco {
        dati: sistema::dati(),
        porta: ascolto.local_addr()?.port(),
        chiave: nel_file(&env, "FISH_AUDIO_API_KEY").or_else(|| std::env::var("FISH_AUDIO_API_KEY").ok()).unwrap_or_default(),
        rete: reqwest::Client::builder().timeout(Duration::from_secs(10)).build()?,
        nomi: Default::default(),
        lettura: Mutex::default(),
        riavvio: Mutex::default(),
        ultima: parking_lot::Mutex::new(Instant::now()),
        riaccendi,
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

    async fn aperta(nome: &str) -> (String, PathBuf, Arc<Banco>) {
        let dati = std::env::temp_dir().join(format!("ultron-voci-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dati);
        let ascolto = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let porta = ascolto.local_addr().unwrap().port();
        let banco = Arc::new(Banco {
            dati: dati.clone(), porta, chiave: String::new(), rete: reqwest::Client::new(), nomi: Default::default(), lettura: Mutex::default(), riavvio: Mutex::default(),
            ultima: parking_lot::Mutex::new(Instant::now()), riaccendi: |_| true,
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
