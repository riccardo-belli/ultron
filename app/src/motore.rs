//! Il motore di Hover, usato come libreria: apre, clicca, scrive e scorre, poi controlla che
//! sullo schermo sia successo davvero.

use crate::cervello::Squadra;
use crate::italiano;
use crate::mano::{self, Gesto, Modello, Pezzo};
use crate::sistema::{self, adatta};
use anyhow::{Context, Result, bail, ensure};
use crate::testa::Testa;
use reflexdesk::engine::Runtime;
use reflexdesk::guard;
use reflexdesk::model::{Frame, Mode, Origin, Rect, WindowInfo};
use reflexdesk::platform::{self, DesktopDriver, LaunchInfo, Native, Pasted, Pointer, Press};
use reflexdesk::settings::{Keys, Prefs, Speech, Vessel};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::time::{Duration, Instant};

pub type Avvisi = Arc<dyn Fn(&str, Value) + Send + Sync>;

pub struct Motore {
    rt: Arc<Runtime>,
    /// Dove stanno i registri.
    cartella: PathBuf,
    /// Quando è finito l'ultimo ordine: subito dopo la pagina si sta ancora riempiendo.
    ultimo: parking_lot::Mutex<Option<Instant>>,
    /// Un ordine alla volta: quello nuovo parte quando il vecchio ha chiuso davvero.
    turno: tokio::sync::Mutex<()>,
    /// Quante volte il mouse o la tastiera hanno messo in pausa un compito.
    pause: Arc<AtomicU64>,
}

/// Dice se la richiesta che ha dato l'ordine è ancora quella buona.
pub type Vale<'a> = &'a (dyn Fn() -> bool + Send + Sync);

/// Com'è finito un ordine.
#[derive(Debug, Clone, Default)]
pub struct Esito {
    /// Il motore ha controllato il risultato sullo schermo.
    pub verificato: bool,
    /// Una risposta o una domanda da leggere, già in italiano.
    pub frase: Option<String>,
    /// Quello che si è letto strada facendo, per il modello.
    pub letto: Option<String>,
}

/// Un file nella cartella Download.
#[derive(Debug, Clone, PartialEq)]
pub struct Scaricato {
    pub nome: String,
    pub mega: f64,
    pub fa: Duration,
    pub in_corso: bool,
}

/// Il browser scrive il file con un nome provvisorio finché non ha finito.
const A_META: &[&str] = &["crdownload", "download", "part", "partial"];

fn in_cartella(cartella: &Path) -> Result<Vec<Scaricato>> {
    let mut file: Vec<Scaricato> = std::fs::read_dir(cartella)?.flatten().filter_map(|f| {
        let nome = f.file_name().into_string().ok().filter(|n| !n.starts_with('.'))?;
        let dati = f.metadata().ok()?;
        let in_corso = Path::new(&nome).extension().and_then(|e| e.to_str()).is_some_and(|e| A_META.contains(&e));
        Some(Scaricato { nome, mega: dati.len() as f64 / 1e6, fa: dati.modified().ok()?.elapsed().unwrap_or_default(), in_corso })
    }).collect();
    file.sort_by_key(|f| (!f.in_corso, f.fa));
    Ok(file)
}

/// «blender-5.1.0-macos-arm64.dmg» detto a voce: «blender 5.1.0 macos arm64».
fn nome_del_file(nome: &str) -> String {
    let nome = Path::new(nome).file_stem().and_then(|n| n.to_str()).unwrap_or(nome).replace(['-', '_', '+'], " ");
    let corto: String = nome.split_whitespace().scan(0, |lungo, p| { *lungo += p.len() + 1; (*lungo <= 44).then_some(p) }).collect::<Vec<_>>().join(" ");
    if corto.is_empty() { nome.chars().take(40).collect() } else { corto }
}

/// Le parole di un nome: «blender-5.3.1-macos.dmg» è blender, 5, 3, 1, macos, dmg.
fn parole_del_nome(nome: &str) -> Vec<String> {
    nome.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).map(str::to_owned).collect()
}

/// Il file che ha quel nome, o tutte le parole dette. Fra più d'uno il nome identico, poi il più recente.
fn quale_file(detto: &str, file: &[(PathBuf, std::time::SystemTime)]) -> Option<PathBuf> {
    let cerca = parole_del_nome(detto);
    let nome = |f: &Path| f.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
    let voto = |f: &Path| {
        let sue = parole_del_nome(&nome(f));
        let stelo = parole_del_nome(f.file_stem().and_then(|n| n.to_str()).unwrap_or_default());
        if sue == cerca || stelo == cerca { 2 } else { u8::from(cerca.iter().all(|p| sue.iter().any(|q| q == p || p.len() >= 4 && q.starts_with(p.as_str())))) }
    };
    file.iter().filter(|(f, _)| !cerca.is_empty() && voto(f) > 0).max_by_key(|(f, quando)| (voto(f), *quando)).map(|(f, _)| f.clone())
}

/// I file di una cartella, senza quelli nascosti e quelli ancora in arrivo.
fn file_di(cartella: &Path) -> Vec<(PathBuf, std::time::SystemTime)> {
    let Ok(voci) = std::fs::read_dir(cartella) else { return Vec::new() };
    voci.flatten().filter_map(|v| {
        let nome = v.file_name().to_string_lossy().to_lowercase();
        let in_arrivo = [".crdownload", ".download", ".part", ".tmp"].iter().any(|e| nome.ends_with(e));
        (!nome.starts_with('.') && !in_arrivo).then(|| v.metadata().ok()).flatten().map(|m| (v.path(), m.created().or_else(|_| m.modified()).unwrap_or(std::time::UNIX_EPOCH)))
    }).collect()
}

/// Un file che esegue qualcosa appena lo si apre.
pub fn esegue(file: &Path) -> bool {
    file.extension().and_then(|e| e.to_str()).is_some_and(|e| sistema::ESEGUONO.contains(&e.to_lowercase().as_str()))
}

fn da_quanto(fa: Duration) -> String {
    match fa.as_secs() {
        0..90 => "adesso".into(),
        s @ 90..5400 => format!("{} minuti fa", (s + 30) / 60),
        s @ 5400..129_600 => match (s + 1800) / 3600 { 1 => "un'ora fa".into(), 24.. => "ieri".into(), ore => format!("{ore} ore fa") },
        s => format!("{} giorni fa", s.div_ceil(86_400)),
    }
}

/// A che punto sono i download, da dire a voce. `prima` è la stessa cartella un attimo fa.
fn a_che_punto(prima: &[Scaricato], ora: &[Scaricato], passati: Duration) -> String {
    let in_corso: Vec<&Scaricato> = ora.iter().filter(|f| f.in_corso).collect();
    let ultimo = ora.iter().find(|f| !f.in_corso);
    match (in_corso.as_slice(), ultimo) {
        ([], None) => "La cartella Download è vuota.".into(),
        ([], Some(f)) => format!("Non sta scaricando niente. L'ultimo è {}, arrivato {}.", nome_del_file(&f.nome), da_quanto(f.fa)),
        ([f, altri @ ..], _) => {
            let velocita = prima.iter().find(|p| p.nome == f.nome).map_or(0.0, |p| (f.mega - p.mega) / passati.as_secs_f64().max(0.1));
            // Chrome chiama il file «Non confermato 1234»: quel nome non dice niente.
            let nome = nome_del_file(&f.nome);
            let nome = if nome.to_lowercase().starts_with("non confermato") || nome.to_lowercase().starts_with("unconfirmed") { "un file".into() } else { nome };
            let passo = if velocita >= 0.5 { format!(", va a {velocita:.0} mega al secondo") } else { " e adesso è quasi fermo".into() };
            let resto = match altri.len() { 0 => String::new(), 1 => " Ce n'è un altro in coda.".into(), n => format!(" Ce ne sono altri {n} in coda.") };
            format!("Sta scaricando {nome}: è a {:.0} mega{passo}.{resto}", f.mega)
        }
    }
}

/// La finestra davanti in questo momento.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Davanti {
    pub app: String,
    pub titolo: String,
    pub indirizzo: String,
}

/// Lì un a capo è un comando che parte. Il campo da solo non lo dice: il Terminale si presenta come «shell».
fn e_un_terminale(app: &str) -> bool {
    ["terminal", "terminale", "iterm", "iterm2", "warp", "ghostty", "wezterm", "alacritty", "kitty", "windows terminal", "windows powershell", "powershell", "pwsh", "cmd", "command prompt", "prompt dei comandi", "windows command processor",
        "processore dei comandi di windows", "console window host", "git bash", "mintty"].contains(&app.to_lowercase().as_str())
}

const MAIUSCOLO: u64 = 1 << 17;

/// Il punto della finestra di Blender dove di norma sta la scena.
fn scena(finestra: &WindowInfo) -> (f64, f64) {
    mano::sullo_schermo(&finestra.bounds, (38.0, 45.0))
}

/// Il foglio trovato è la finestra intera, dal titolo in giù: l'app non ha ancora disegnato niente.
fn tutta_bianca(foglio: &Rect) -> bool {
    foglio.y < 8.0 && foglio.h > 88.0 && foglio.w > 94.0
}

/// Blender non ha preso la riga, o l'utente si è messo in mezzo: la console non deve restare al posto della
/// scena. Si aspetta che le mani siano ferme. Gli appunti dell'utente tornano quando la riga è stata letta:
/// un Blender bloccato la incolla tardi, e al suo posto farebbe girare quello che aveva copiato lui.
/// Senza l'Invio non gira niente, e bastano pochi secondi.
fn rimetti_la_scena(chi: &Runtime, finestra: &WindowInfo, prestito: Option<(platform::Loan, Duration)>, leggi: &dyn Fn(&[&str]) -> Option<Value>) {
    let da = Instant::now();
    let (mut console, mut prestito) = (true, prestito);
    while da.elapsed() < Duration::from_secs(60) && (console || prestito.is_some()) {
        std::thread::sleep(Duration::from_millis(100));
        prestito = prestito.filter(|(_, quanto)| da.elapsed() < *quanto);
        if leggi(&["annullato", "cominciato", "finito", "rimesso", "errore"]).is_some() {
            return;
        }
        // Con un'altra app davanti si aspetta che l'utente torni su Blender, senza bloccare le altre richieste.
        if console && platform::hands_off() > 0.8 && platform::active(finestra.pid) && let Some(biglietto) = chi.lock.begin() {
            let vivo = || chi.lock.live(biglietto);
            let fatto = platform::hover(finestra, scena(finestra)).and_then(|()| platform::press(finestra, &[Press::Key { code: 96, flags: MAIUSCOLO }], &vivo));
            chi.lock.finish(biglietto);
            console = fatto.is_err();
        }
    }
}

impl Motore {
    pub fn nuovo(cartella: &Path, squadra: Arc<Squadra>, avvisi: Avvisi, compiti: tokio::runtime::Handle) -> Result<Self> {
        guard::use_spoken_policy();
        reflexdesk::providers::answer_in_italian();
        reflexdesk::providers::use_open_claude(Box::new(move |testo, immagine| Box::pin(Arc::clone(&squadra).chiedi(testo, immagine))));
        let prefs = Prefs { vessel: Vessel::Claude, voice: Speech::Text, reflex: false, screen: true, onboarded: true, control_mode: Mode::Drive, ..Prefs::default() };
        let device = Arc::new(Native);
        let rt = {
            let testa = Testa::default();
            let caduta = Arc::clone(&testa.caduta);
            let chiavi = Keys::google_only(crate::decisione::CHIAVE.get().map_or("", String::as_str));
            let rt = Arc::new(Runtime::new(cartella.to_owned(), device.clone(), chiavi, prefs, Arc::new(testa), avvisi)?);
            crate::decisione::tieni_acceso(&rt, caduta, &compiti);
            rt
        };
        *rt.mode.lock().unwrap() = Mode::Drive;
        let sorvegliato = Arc::clone(&rt);
        let pause = Arc::new(AtomicU64::new(0));
        let conta = Arc::clone(&pause);
        std::thread::Builder::new().name("sorveglia".into()).spawn(move || {
            let _compiti = compiti.enter();
            let mut prima = "idle";
            let mut fermate = 0;
            let mut sequenza = sorvegliato.lock.sequence();
            loop {
                // Escape due volte ferma tutto. Il controllo si riaggancia da solo quando arriva il permesso.
                let _ = device.monitor(sorvegliato.lock.clone());
                let ora = sorvegliato.lock.emergencies();
                if ora != fermate {
                    fermate = ora;
                    sorvegliato.stop();
                    sorvegliato.event("emergenza", Value::Null);
                }
                let stato = sorvegliato.lock.state();
                if stato != prima {
                    prima = stato;
                    if stato == "paused" {
                        conta.fetch_add(1, SeqCst);
                    }
                    sorvegliato.event("state", serde_json::json!({"state": stato}));
                }
                sequenza = sorvegliato.lock.wait_change(sequenza, Duration::from_millis(1600));
            }
        })?;
        Ok(Self { rt, cartella: cartella.to_owned(), ultimo: parking_lot::Mutex::default(), turno: tokio::sync::Mutex::default(), pause })
    }

    /// I permessi che mancano nelle impostazioni del computer, o niente.
    pub fn manca(&self) -> Vec<&'static str> {
        sistema::mancano(&self.rt.device.permissions())
    }

    pub fn pronto(&self) -> bool {
        self.rt.device.drive_ready()
    }

    pub fn permessi(&self) -> String {
        format!("{:?}", self.rt.device.permissions())
    }

    pub fn ferma(&self) {
        self.rt.stop();
    }

    /// Riprende un compito messo in pausa dal mouse o dalla tastiera.
    pub fn riprendi(&self) -> bool {
        self.rt.resume()
    }

    pub fn pause(&self) -> u64 {
        self.pause.load(SeqCst)
    }

    pub fn stato(&self) -> &'static str {
        self.rt.lock.state()
    }

    pub fn conferma(&self, nonce: &str, si: bool) -> Result<()> {
        self.rt.respond(nonce, si)
    }

    pub async fn libero(&self) {
        let da = Instant::now();
        while self.rt.lock.state() != "idle" && da.elapsed() < Duration::from_secs(3) {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }

    pub async fn esegui(&self, ordine: &str, vale: Vale<'_>) -> Result<Esito> {
        let _turno = self.turno.lock().await;
        let esito = self.prova_a_eseguire(ordine, vale).await;
        *self.ultimo.lock() = Some(Instant::now());
        esito
    }

    /// Un giro del motore. Se nel frattempo arriva uno stop lo ferma, anche quando lo stop cade
    /// nell'istante in cui il motore sta partendo.
    async fn un_giro(&self, ordine: &str, vale: Vale<'_>) -> Result<Value> {
        ensure!(vale(), "stopped");
        let giro = self.rt.run(uuid::Uuid::new_v4().to_string(), ordine.to_owned(), Origin::Local);
        tokio::pin!(giro);
        loop {
            tokio::select! {
                biased;
                esito = &mut giro => return esito,
                () = tokio::time::sleep(Duration::from_millis(8)) => if !vale() && self.rt.lock.state() != "idle" {
                    self.rt.stop();
                },
            }
        }
    }

    async fn prova_a_eseguire(&self, ordine: &str, vale: Vale<'_>) -> Result<Esito> {
        ensure!(self.pronto(), "manca il permesso Accessibilità");
        let da = Instant::now();
        let prima = self.davanti().await.unwrap_or_default();
        let mut scartati = 0;
        let pause = self.pause();
        let dettagli = loop {
            match self.un_giro(ordine, vale).await {
                Err(e) if !vale() => return Err(e),
                // Il clic è partito e la pagina è cambiata sotto gli occhi del controllo: è quello che si voleva.
                Err(e) if self.e_cambiato(ordine, &prima, &e, vale).await => {
                    return Ok(Esito { verificato: true, ..Esito::default() });
                }
                // L'utente ha preso il mouse: non si riprova.
                Err(e) if self.pause() != pause => return Err(e),
                // Il compito di prima ha appena smesso e sta chiudendo.
                Err(e) if da.elapsed() < Duration::from_secs(3) && (e.to_string().contains("still closing") || e.to_string().contains("stop your current task")) => {
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
                // La pagina si muoveva ancora e il motore ha rinunciato prima di toccarla: si riprova da capo.
                Err(e) if scartati < 3 && e.to_string().to_lowercase().contains("discarded the action") => {
                    tracing::info!("Scartato: {e:#}");
                    scartati += 1;
                    tokio::time::sleep(Duration::from_millis(350 * scartati)).await;
                }
                esito => break esito?,
            }
        };
        // Il motore non è sicuro, ma dopo un clic l'indirizzo è un altro.
        if dettagli["verified"] != true && crate::elenco::e_un_clic(ordine)
            && self.davanti().await.is_ok_and(|d| !d.indirizzo.is_empty() && d.indirizzo != prima.indirizzo)
        {
            return Ok(Esito { verificato: true, ..Esito::default() });
        }
        let testo = |chiave: &str| dettagli[chiave].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        // Il motore preme la scorciatoia e non guarda: che la scheda sia un'altra si vede dal titolo.
        let verificato = dettagli["verified"].as_bool().unwrap_or(false)
            || matches!(ordine, "close tab" | "new tab" | "go back" | "go forward") && self.e_un_altra(&prima, vale).await;
        let risposta = testo("answer");
        // Le aperture e le scorciatoie rispondono con ricevute in inglese: si leggono solo se qualcosa non torna.
        let ricevuta = dettagli.get("destination").is_some() || dettagli["route"] == "shortcut" || dettagli.get("steps").is_none();
        let frase = match risposta {
            Some(r) if ricevuta => if verificato { None } else { italiano::problema(&r) },
            // Fatto e controllato: sullo schermo si vede già.
            Some(_) if verificato && dettagli["clarification"] != true => None,
            Some(r) => Some(italiano::problema(&r).unwrap_or(r)),
            None => None,
        };
        Ok(Esito { verificato, frase, letto: None })
    }

    /// Davanti c'è un'altra pagina rispetto a prima: si aspetta al massimo otto decimi.
    async fn e_un_altra(&self, prima: &Davanti, vale: Vale<'_>) -> bool {
        let da = Instant::now();
        while vale() && da.elapsed() < Duration::from_millis(800) {
            if self.davanti().await.is_ok_and(|d| d.titolo != prima.titolo || d.indirizzo != prima.indirizzo) {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
        false
    }

    async fn e_cambiato(&self, ordine: &str, prima: &Davanti, errore: &anyhow::Error, vale: Vale<'_>) -> bool {
        // In «vai lì e apri quello» l'indirizzo cambia già con la prima metà.
        if crate::elenco::composto(ordine) {
            return false;
        }
        let testo = format!("{errore:#}").to_lowercase();
        let inviato = ["changed during capture", "check its result", "couldn’t confirm a change", "no stable change", "window changed", "focus changed"].iter().any(|p| testo.contains(p));
        if !inviato {
            return false;
        }
        // Un sito lento cambia indirizzo anche due secondi dopo il clic.
        for _ in 0..32 {
            if !vale() {
                return false;
            }
            if self.davanti().await.is_ok_and(|d| !d.app.is_empty() && (d.app != prima.app || (!d.indirizzo.is_empty() && d.indirizzo != prima.indirizzo))) {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
        false
    }

    /// Apre una cartella e controlla che il programma delle cartelle sia davanti con quella finestra.
    pub async fn cartella(&self, nome: &str, vale: Vale<'_>) -> Result<Esito> {
        let percorso = sistema::cartella(nome).context("cartella personale")?;
        ensure!(percorso.is_dir(), "la cartella non esiste");
        ensure!(vale(), "stopped");
        let aperte = self.finestre().await;
        ensure!(sistema::apri(&percorso).await?, adatta("il Finder non ha aperto la cartella"));
        self.fai_venire_davanti(&aperte).await;
        let da = Instant::now();
        while da.elapsed() < Duration::from_secs(3) {
            if self.davanti().await.is_ok_and(|d| d.app.eq_ignore_ascii_case(sistema::ESPLORA)) {
                return Ok(Esito { verificato: true, ..Esito::default() });
            }
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
        bail!(adatta("il Finder non è arrivato davanti"))
    }

    /// Dove le finestre nuove non vengono davanti da sole, ci si porta quella comparsa dopo `prima`.
    async fn fai_venire_davanti(&self, prima: &[WindowInfo]) {
        let da = Instant::now();
        while !sistema::VENGONO_DAVANTI && da.elapsed() < Duration::from_millis(2500) {
            let ora = self.finestre().await;
            match ora.iter().position(|f| prima.iter().all(|p| p.id != f.id)) {
                Some(0) => return,
                // Un attimo le serve comunque per arrivare da sola.
                Some(posto) if da.elapsed() > Duration::from_millis(500) => {
                    self.porta(ora[posto].clone()).await;
                    return;
                }
                _ if ora.first().map(|f| f.id) != prima.first().map(|f| f.id) => return,
                _ => tokio::time::sleep(Duration::from_millis(80)).await,
            }
        }
    }

    /// Cerca un file per nome dove l'utente li tiene, solo al primo livello. «latest» è l'ultimo scaricato.
    pub async fn trova_file(&self, nome: &str) -> Result<Option<PathBuf>> {
        let scaricati = sistema::cartella("Downloads").context("cartella personale")?;
        let nome = nome.trim().to_owned();
        Ok(tokio::task::spawn_blocking(move || {
            let scaricati = file_di(&scaricati);
            if ["latest", "latest download", "last", "last download", "newest", "ultimo"].contains(&nome.to_lowercase().as_str()) {
                return scaricati.into_iter().max_by_key(|(_, quando)| *quando).map(|(f, _)| f);
            }
            // Un disco appena aperto viene prima dell'immagine da cui arriva.
            let montati: Vec<_> = sistema::dischi().iter().flat_map(|d| file_di(d)).filter(|(f, _)| f.extension().and_then(|e| e.to_str()).is_some_and(|e| sistema::NEL_DISCO.contains(&e.to_lowercase().as_str()))).collect();
            quale_file(&nome, &montati).or_else(|| quale_file(&nome, &scaricati))
                .or_else(|| ["Desktop", "Documents", "Pictures", "Movies", "Music"].iter().find_map(|c| quale_file(&nome, &file_di(&sistema::cartella(c)?))))
        }).await?)
    }

    /// Un file da buttare: solo se il nome è proprio quello, e mai dentro un disco montato.
    pub async fn trova_identico(&self, nome: &str) -> Result<Option<PathBuf>> {
        let cerca = parole_del_nome(nome);
        Ok(tokio::task::spawn_blocking(move || {
            ["Downloads", "Desktop", "Documents", "Pictures", "Movies", "Music"].iter().filter_map(|c| sistema::cartella(c)).flat_map(|c| file_di(&c)).map(|(f, _)| f)
                .find(|f| !cerca.is_empty() && [f.file_name(), f.file_stem()].into_iter().flatten().filter_map(|n| n.to_str()).any(|n| parole_del_nome(n) == cerca))
        }).await?)
    }

    /// Svuota i registri: quello del motore e quello dell'ultima accensione, che contiene le richieste.
    pub fn scorda_il_registro(&self) -> Result<()> {
        self.rt.store.clear_journal()?;
        self.rt.store.clear_conversation()?;
        for nome in ["actions.vecchio.jsonl", "ultron.log"] {
            let file = self.cartella.join(nome);
            if file.is_file() {
                // «Avvia Ultron.command» ci scrive in coda, quindi dopo averlo svuotato si continua dall'inizio.
                std::fs::OpenOptions::new().write(true).open(&file)?.set_len(0)?;
            }
        }
        Ok(())
    }

    /// Sposta un file nel Cestino, da dove si può riprendere.
    pub async fn cestina(&self, file: &Path, vale: Vale<'_>) -> Result<Esito> {
        ensure!(vale(), "stopped");
        let da_togliere = file.to_owned();
        let tolto = tokio::task::spawn_blocking(move || platform::trash(&da_togliere)).await?;
        ensure!(tolto && !file.exists(), "il file non si lascia spostare nel Cestino");
        Ok(Esito { verificato: true, ..Esito::default() })
    }

    /// Che cosa c'è in una cartella, dal più recente.
    pub async fn contenuto(&self, nome: &'static str) -> Result<String> {
        let cartella = sistema::cartella(nome).context("cartella personale")?;
        tokio::task::spawn_blocking(move || {
            let tutti = in_cartella(&cartella).with_context(|| format!("la cartella {nome} non si lascia leggere"))?;
            let righe: Vec<String> = tutti.iter().take(15).map(|f| format!("«{}»{}, {}", f.nome, if f.in_corso { " ancora in arrivo" } else { "" }, da_quanto(f.fa))).collect();
            Ok(format!("Nella cartella {nome} ci sono {} elementi. I più recenti: {}", tutti.len(), righe.join("; ")))
        }).await?
    }

    /// Un gesto a mano sulla finestra davanti. Se l'utente prende il mouse si lascia subito.
    pub async fn a_mano(&self, gesto: Gesto, vale: Vale<'_>) -> Result<Esito> {
        let _turno = self.turno.lock().await;
        ensure!(self.pronto(), "manca il permesso Accessibilità");
        let finestra = self.finestre().await.into_iter().next().context("Focus a desktop window first")?;
        ensure!(!guard::private_window(&finestra), "private window");
        ensure!(vale(), "stopped");
        let biglietto = self.rt.lock.begin().context("finish or stop your current task")?;
        let (chi, posto) = (Arc::clone(&self.rt), finestra.bounds);
        // Una scena in 3D si ridisegna con calma: guardarla subito mostra ancora quella di prima.
        let calma = if finestra.app.eq_ignore_ascii_case("blender") { 800 } else { 250 };
        let esito = tokio::task::spawn_blocking(move || {
            let vivo = || chi.lock.live(biglietto);
            // Appena acceso, o con la barra appena toccata, il fuoco è nostro: tasti e tratti andrebbero persi.
            platform::give_focus(&finestra);
            match gesto {
                Gesto::Disegna { foglio, tratti } => platform::draw(&finestra, &mano::da_tracciare(&posto, &foglio, &tratti), &vivo),
                Gesto::Clicca(x, y) => platform::click_at(&finestra, mano::sullo_schermo(&posto, (x, y))),
                // Blender dà retta alla parte su cui sta il mouse: per i suoi tasti serve la scena.
                Gesto::Tasti(tasti) => {
                    if finestra.app.eq_ignore_ascii_case("blender") {
                        platform::hover(&finestra, mano::sullo_schermo(&posto, (38.0, 45.0)))?;
                    }
                    platform::press(&finestra, &tasti, &vivo)
                }
            }
        }).await;
        self.rt.lock.finish(biglietto);
        *self.ultimo.lock() = Some(Instant::now());
        tokio::time::sleep(Duration::from_millis(calma)).await;
        esito??;
        // Che cosa è venuto fuori lo guarda il modello.
        Ok(Esito::default())
    }

    /// Costruisce un modello nella finestra di Blender davanti, mentre viene ancora scritto. Il codice che
    /// gira lì dentro è sempre `blender/costruisci.py`: dal modello linguistico passano solo i pezzi, come
    /// dati. `prima` è l'ultimo modello, per quando si aggiunge qualcosa e in scena non c'è più. `in_scena`
    /// dice che cosa è arrivato in Blender, anche quando ci si ferma prima della fine.
    pub async fn costruisci(&self, cantiere: &parking_lot::Mutex<Modello>, prima: &[Pezzo], in_scena: &parking_lot::Mutex<Option<Modello>>, vale: Vale<'_>) -> Result<Esito> {
        let _turno = self.turno.lock().await;
        ensure!(self.pronto(), "manca il permesso Accessibilità");
        let finestra = self.finestre().await.into_iter().next().context("Focus a desktop window first")?;
        ensure!(finestra.app.eq_ignore_ascii_case("blender"), "Blender non è davanti");
        let cartella = crate::dati().join("blender");
        let dove = cartella.to_str().filter(|d| !d.contains(['"', '\n'])).context("cartella dei dati")?.to_owned();
        let gettone = format!("{}-{}", std::process::id(), std::time::UNIX_EPOCH.elapsed()?.as_millis());
        std::fs::create_dir_all(&cartella)?;
        std::fs::write(cartella.join("costruisci.py"), include_str!("../blender/costruisci.py"))?;
        let da = Instant::now();
        while { let c = cantiere.lock(); c.pezzi.is_empty() && !c.chiuso } {
            ensure!(vale(), "stopped");
            ensure!(da.elapsed() < Duration::from_secs(40), "il modello non arriva");
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
        // Il file si cambia in un colpo solo, così chi legge non lo trova mai a metà.
        let scrivi = |m: &Modello| -> Result<()> {
            let dati = serde_json::json!({ "gettone": gettone, "come": m.come, "pezzi": m.pezzi, "prima": prima, "chiuso": m.chiuso, "intero": m.intero });
            std::fs::write(cartella.join("blender.tmp"), serde_json::to_vec(&dati)?)?;
            Ok(sistema::scambia(&cartella.join("blender.tmp"), &cartella.join("blender.json"))?)
        };
        let mut scritto = cantiere.lock().clone();
        ensure!(!scritto.pezzi.is_empty(), "il modello è arrivato vuoto");
        scrivi(&scritto)?;
        ensure!(vale(), "stopped");
        let biglietto = self.rt.lock.begin().context("finish or stop your current task")?;
        let esito_di = {
            let (file, gettone) = (cartella.join("blender-esito.json"), gettone.clone());
            move |stato: &[&str]| -> Option<Value> {
                let scritto: Value = serde_json::from_slice(&std::fs::read(&file).ok()?).ok()?;
                (scritto["gettone"] == gettone.as_str() && stato.iter().any(|s| scritto["stato"] == *s)).then_some(scritto)
            }
        };
        let (chi, leggi, blender) = (Arc::clone(&self.rt), esito_di.clone(), cartella.join("blender.json"));
        let mio = gettone.clone();
        let annullato = serde_json::to_vec(&serde_json::json!({ "gettone": gettone, "annullato": true }))?;
        let partito = tokio::task::spawn_blocking(move || -> Result<bool> {
            const COMANDO: u64 = 1 << 20;
            let vivo = || chi.lock.live(biglietto);
            let batti = |code: i32, flags: u64| -> Result<()> {
                // Blender dà i tasti a quello che sta sotto il mouse.
                platform::hover(&finestra, scena(&finestra))?;
                platform::press(&finestra, &[Press::Key { code, flags }], &vivo)
            };
            platform::give_focus(&finestra);
            // Una mano che si allontana dal mouse in questo mezzo secondo non è un «fermati».
            platform::expect_moves(2.0);
            // Esc chiude la schermata iniziale. La prima volta in assoluto ce n'è più d'una, una sopra l'altra: un
            // avviso sulla scheda video e la scelta di lingua e tasti. Senza niente da chiudere Esc non fa niente.
            for _ in 0..3 {
                batti(53, 0)?;
                std::thread::sleep(Duration::from_millis(110));
            }
            // Maiusc+F4 mette la console al posto della scena sotto il mouse.
            batti(118, MAIUSCOLO)?;
            let mut prestito = None;
            let mut lancia = || -> Result<bool> {
                batti(36, MAIUSCOLO)?;
                let riga = platform::lend_clipboard(&format!("exec(open(r\"{dove}/costruisci.py\", encoding=\"utf-8\").read(), {{\"DOVE\": r\"{dove}\", \"GETTONE\": \"{mio}\"}})"))?;
                batti(9, COMANDO)?;
                prestito = Some((riga, Duration::from_secs(3)));
                batti(36, 0)?;
                if let Some((_, quanto)) = &mut prestito {
                    *quanto = Duration::from_secs(60);
                }
                let da = Instant::now();
                while da.elapsed() < Duration::from_secs(6) {
                    if leggi(&["cominciato", "finito", "errore"]).is_some() {
                        return Ok(true);
                    }
                    ensure!(vivo(), "Input stopped");
                    std::thread::sleep(Duration::from_millis(40));
                }
                Ok(false)
            };
            let esito = lancia();
            if !matches!(esito, Ok(true)) {
                // Se la riga arriva tardi non deve costruire niente.
                std::fs::write(&blender, annullato)?;
                std::thread::spawn(move || rimetti_la_scena(&chi, &finestra, prestito, &leggi));
            }
            esito
        }).await;
        self.rt.lock.finish(biglietto);
        *self.ultimo.lock() = Some(Instant::now());
        ensure!(partito??, "Blender non ha preso il modello");
        *in_scena.lock() = Some(scritto.clone());
        // Il mouse è già libero: da qui si passano i pezzi che arrivano e si aspetta che siano in piedi.
        let mut novita = Instant::now();
        loop {
            let ora = cantiere.lock().clone();
            if ora != scritto {
                scrivi(&ora)?;
                *in_scena.lock() = Some(ora.clone());
                scritto = ora;
                novita = Instant::now();
            }
            if !vale() {
                scrivi(&Modello { chiuso: true, intero: scritto.intero, ..scritto })?;
                bail!("stopped");
            }
            if let Some(esito) = esito_di(&["finito", "rimesso", "errore"]) {
                // Una modifica andata male è tornata indietro: quello che c'è in scena è il modello di prima.
                if esito["stato"] == "errore" && scritto.come == Some("again") {
                    *in_scena.lock() = None;
                }
                // Non c'era niente da modificare: è venuto fuori un modello nuovo.
                if esito["stato"] == "finito" && scritto.come == Some("again") && !scritto.intero {
                    *in_scena.lock() = Some(Modello { come: Some("new"), ..scritto.clone() });
                }
                ensure!(esito["stato"] != "errore", "Blender: {}", esito["perche"].as_str().unwrap_or("errore"));
                if esito["stato"] == "rimesso" {
                    return Ok(Esito { frase: Some("La modifica si è fermata a metà e ho rimesso il modello com'era.".into()), ..Esito::default() });
                }
                if !scritto.intero {
                    return Ok(Esito { frase: Some(format!("Il modello si è fermato a metà: in Blender ci sono {} pezzi.", esito["pezzi"])), ..Esito::default() });
                }
                ensure!(scritto.chiuso && esito["pezzi"].as_u64().is_some_and(|n| n >= scritto.pezzi.len() as u64), "in Blender mancano dei pezzi");
                return Ok(Esito { verificato: true, ..Esito::default() });
            }
            ensure!(novita.elapsed() < Duration::from_secs(20), "Blender non ha finito il modello");
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
    }

    /// Il foglio bianco nella foto di una finestra da disegno, in percentuale.
    pub async fn foglio(&self, foto: &Frame) -> Option<(Rect, bool)> {
        let jpeg = foto.jpeg.clone();
        tokio::task::spawn_blocking(move || platform::sheet(&jpeg)).await.ok().flatten()
    }

    /// Che cosa c'è sotto quel punto della finestra davanti, e di quale app è.
    pub async fn sotto(&self, punto: (f64, f64)) -> Option<Pointer> {
        let finestra = self.finestre().await.into_iter().next()?;
        let (x, y) = mano::sullo_schermo(&finestra.bounds, punto);
        tokio::task::spawn_blocking(move || platform::at(x, y)).await.ok().flatten()
    }

    /// L'app si vede sullo schermo che l'utente ha davanti, non solo in un altro spazio.
    pub async fn si_vede(&self, app: &str, entro: Duration) -> bool {
        let da = Instant::now();
        loop {
            if self.finestre().await.iter().any(|f| italiano::stessa_app(&f.app, app)) {
                return true;
            }
            if da.elapsed() >= entro {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(90)).await;
        }
    }

    /// Un'app scaricata: il sistema può fermarla per chiedere all'utente, e lì non si risponde al posto suo.
    async fn parte(&self, app: &str, vale: Vale<'_>) -> Result<Esito> {
        let (da, mut chiesto) = (Instant::now(), None::<Instant>);
        while da.elapsed() < Duration::from_secs(20) {
            ensure!(vale(), "stopped");
            let finestre = self.finestre().await;
            if let Some(posto) = finestre.iter().position(|f| italiano::stessa_app(&f.app, app)) {
                if posto > 0 && !self.porta(finestre[posto].clone()).await {
                    return Ok(Esito { frase: Some(format!("{app} è aperto, ma resta dietro alle altre finestre.")), ..Esito::default() });
                }
                return Ok(Esito { verificato: true, ..Esito::default() });
            }
            if tokio::task::spawn_blocking(platform::system_asks).await.unwrap_or(false) {
                // La stessa finestra compare anche mentre controlla il file, e poi se ne va da sola.
                if chiesto.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(1800) {
                    return Ok(Esito { frase: Some(adatta(&format!("macOS vuole il tuo sì per aprire {app}, perché arriva da internet. Premi Apri tu."))), ..Esito::default() });
                }
            } else {
                chiesto = None;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        Ok(Esito { frase: Some(format!("{app} è partito, ma non vedo ancora la sua finestra.")), ..Esito::default() })
    }

    /// Apre un file con il suo programma. Di un'immagine disco dice che cosa contiene.
    pub async fn apri_file(&self, file: &Path, vale: Vale<'_>) -> Result<Esito> {
        ensure!(vale(), "stopped");
        let app = sistema::e_una_app(file).then(|| file.file_stem().and_then(|n| n.to_str()).unwrap_or_default().to_owned());
        if let Some(app) = &app && tokio::task::spawn_blocking(platform::system_asks).await.unwrap_or(false) {
            // Aprirla di nuovo metterebbe una seconda domanda sopra la prima.
            return self.parte(app, vale).await;
        }
        let (prima, aperte) = (sistema::dischi(), self.finestre().await);
        let aperto = sistema::apri(file).await?;
        let nome = file.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        ensure!(aperto, adatta(&format!("macOS non ha aperto {nome}")));
        if let Some(app) = &app {
            return self.parte(app, vale).await;
        }
        if cfg!(windows) && sistema::installa(file) {
            // La domanda di Windows può comparire un attimo dopo.
            for _ in 0..6 {
                if tokio::task::spawn_blocking(platform::system_asks).await.unwrap_or(false) {
                    return Ok(Esito { frase: Some(format!("Windows vuole il tuo sì per aprire {nome}. Premilo tu, poi dimmi di continuare.")), ..Esito::default() });
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
        if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case(sistema::IMMAGINE)) {
            self.fai_venire_davanti(&aperte).await;
            let letto = sistema::installa(file).then(|| format!("{nome} è partito. Se compare la sua finestra va seguita con Click sui suoi pulsanti, finché dice che ha finito"));
            return Ok(Esito { verificato: letto.is_none(), frase: None, letto });
        }
        // Un'immagine grande si controlla prima di comparire.
        let da = Instant::now();
        while da.elapsed() < Duration::from_secs(40) {
            ensure!(vale(), "stopped");
            tokio::time::sleep(Duration::from_millis(200)).await;
            if let Some(nuovo) = sistema::dischi().into_iter().find(|d| !prima.contains(d)) {
                tokio::time::sleep(Duration::from_millis(300)).await;
                let dentro: Vec<String> = file_di(&nuovo).iter().filter_map(|(f, _)| f.file_name().and_then(|n| n.to_str()).map(str::to_owned)).take(12).collect();
                return Ok(Esito { verificato: true, frase: None, letto: Some(format!("{nome} è aperto come disco «{}». Contiene: {}", nuovo.file_name().map_or_else(|| nuovo.to_string_lossy(), |n| n.to_string_lossy()), dentro.join(", "))) });
            }
        }
        Ok(Esito { verificato: true, frase: None, letto: Some(format!("{nome} è aperto, ma non è comparso nessun disco nuovo: forse era già montato")) })
    }

    /// A che punto sono i download: si guarda la cartella due volte, così si sa anche quanto vanno veloci.
    pub async fn scaricati(&self) -> Result<String> {
        let cartella = sistema::cartella("Downloads").context("cartella personale")?;
        tokio::task::spawn_blocking(move || {
            let prima = in_cartella(&cartella).context("la cartella Download non si lascia leggere")?;
            if !prima.iter().any(|f| f.in_corso) {
                return Ok(a_che_punto(&prima, &prima, Duration::ZERO));
            }
            let da = Instant::now();
            std::thread::sleep(Duration::from_millis(700));
            Ok(a_che_punto(&prima, &in_cartella(&cartella)?, da.elapsed()))
        }).await?
    }

    /// Le finestre aperte su tutti gli schermi, da quella davanti. Una privata non dice il suo titolo.
    pub async fn finestre(&self) -> Vec<WindowInfo> {
        tokio::task::spawn_blocking(platform::all_windows).await.unwrap_or_default()
    }

    /// La finestra davanti è di quell'app e risponde, per tre volte di fila: mentre si prepara lo fa a tratti.
    pub async fn risponde(&self, app: &str) -> bool {
        if !cfg!(windows) {
            return true;
        }
        for volta in 0..3 {
            if volta > 0 {
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
            let Some(finestra) = self.finestre().await.into_iter().next().filter(|f| f.app.eq_ignore_ascii_case(app)) else { return false };
            if !tokio::task::spawn_blocking(move || platform::responds(&finestra)).await.unwrap_or(false) {
                return false;
            }
        }
        true
    }

    /// Le finestre a tutto schermo negli altri spazi: si raggiungono aprendo la loro app.
    pub async fn altrove(&self) -> Vec<WindowInfo> {
        tokio::task::spawn_blocking(platform::full_screen_elsewhere).await.unwrap_or_default()
    }

    /// Lo stesso elenco per il modello: un'app per riga, con i titoli.
    pub async fn finestre_scritte(&self) -> String {
        let (qui, altrove) = tokio::join!(self.finestre(), self.altrove());
        let altrove: Vec<String> = altrove.into_iter().filter(|f| !guard::private_window(f))
            .map(|f| format!("{} «{}»", f.app, self.pulisci(&f.title).chars().take(70).collect::<String>())).collect();
        let mut app: Vec<(String, Vec<String>)> = Vec::new();
        for f in qui.into_iter().filter(|f| !guard::private_window(f)) {
            let titolo = format!("«{}»", self.pulisci(&f.title).chars().take(70).collect::<String>());
            match app.iter_mut().find(|(nome, _)| *nome == f.app) {
                Some((_, titoli)) => titoli.push(titolo),
                None => app.push((f.app, vec![titolo])),
            }
        }
        let mut scritte = app.into_iter().take(12).map(|(nome, titoli)| {
            let quante = if titoli.len() > 1 { format!(" ({} finestre)", titoli.len()) } else { String::new() };
            format!("{nome}{quante}: {}", titoli.into_iter().take(5).collect::<Vec<_>>().join(", "))
        }).collect::<Vec<_>>().join("; ");
        if !altrove.is_empty() {
            scritte += &format!("{}aperte a tutto schermo in un altro spazio: {}", if scritte.is_empty() { "" } else { "; " }, altrove.join(", "));
        }
        scritte
    }

    /// Preme il pulsante rosso di ogni finestra. Restituisce quante se ne sono chiuse davvero: chi ha
    /// un documento da salvare lo chiede e resta aperto.
    pub async fn chiudi(&self, quali: Vec<WindowInfo>, vale: Vale<'_>) -> usize {
        let numeri: Vec<u64> = quali.iter().map(|f| f.id).collect();
        for f in quali {
            if !vale() {
                break;
            }
            let _ = tokio::task::spawn_blocking(move || platform::close_window(&f)).await;
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
        tokio::time::sleep(Duration::from_millis(450)).await;
        let restano = self.finestre().await;
        numeri.iter().filter(|n| !restano.iter().any(|f| f.id == **n)).count()
    }

    /// Porta davanti quella finestra e controlla che ci sia arrivata.
    pub async fn porta(&self, finestra: WindowInfo) -> bool {
        let quale = finestra.clone();
        let _ = tokio::task::spawn_blocking(move || platform::raise_window(&quale)).await;
        let da = Instant::now();
        while da.elapsed() < Duration::from_millis(1500) {
            if self.finestre().await.first().is_some_and(|f| f.id == finestra.id) {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
        false
    }

    /// Incolla più righe nel campo con il cursore. Nel Terminale mai: lì un a capo è un comando che parte.
    pub async fn incolla(&self, testo: &str, vale: Vale<'_>) -> Result<Esito> {
        let davanti = self.finestre().await.into_iter().next().context("Focus a desktop window first")?;
        ensure!(!guard::private_window(&davanti), "private window");
        ensure!(!e_un_terminale(&davanti.app), "nel Terminale non si incolla");
        let testo = testo.to_owned();
        ensure!(vale(), "stopped");
        match tokio::task::spawn_blocking(move || {
            platform::give_focus(&davanti);
            platform::paste(davanti.pid, &testo)
        }).await? {
            Pasted::Seen => Ok(Esito { verificato: true, ..Esito::default() }),
            // Documenti Google e altri non si lasciano rileggere: lo guarda il modello.
            Pasted::Sent => Ok(Esito::default()),
            Pasted::Terminal => bail!("nel Terminale non si incolla"),
            Pasted::WindowChanged => bail!("focus changed"),
            Pasted::NoField => bail!("il cursore non è in un campo di testo"),
        }
    }

    /// Dove sta il mouse e che cosa c'è sotto. Vuoto sopra una finestra privata.
    pub async fn cursore(&self) -> Option<Pointer> {
        let mut p = tokio::task::spawn_blocking(platform::pointer).await.ok().flatten()?;
        (p.label, p.window, p.selected) = (self.pulisci(&p.label), self.pulisci(&p.window), self.pulisci(&p.selected));
        Some(p)
    }

    /// Una foto di tutto lo schermo, oppure di quello che c'è intorno al mouse con il mouse disegnato.
    pub async fn panorama(&self, intorno: Option<&Pointer>) -> Option<String> {
        let schermi = { let d = Arc::clone(&self.rt.device); tokio::task::spawn_blocking(move || d.displays(false)).await.ok()?.ok()? };
        let schermo = match intorno {
            Some(p) => schermi.iter().find(|s| s.id == p.display),
            None => schermi.iter().find(|s| s.primary),
        }?.id;
        let parte = intorno.map(|p| Rect { x: p.x - 380.0, y: p.y - 260.0, w: 760.0, h: 520.0 });
        let finestre = self.finestre().await;
        tokio::task::spawn_blocking(move || platform::snapshot(schermo, parte, if parte.is_some() { 1100.0 } else { 1500.0 }, &finestre, parte.is_some())).await.ok()?
    }

    /// L'elenco degli oggetti di Blender, in grande: nella foto della finestra i nomi sono troppo piccoli.
    pub async fn oggetti_in_scena(&self, foto: &Frame) -> Option<String> {
        if !foto.window.app.eq_ignore_ascii_case("blender") {
            return None;
        }
        let schermo = { let d = Arc::clone(&self.rt.device); tokio::task::spawn_blocking(move || d.displays(false)).await.ok()?.ok()? }.into_iter().find(|s| s.primary)?.id;
        let f = foto.window.bounds;
        let parte = Rect { x: f.x + f.w * 0.82, y: f.y + f.h * 0.07, w: f.w * 0.18, h: f.h * 0.45 };
        let finestre = self.finestre().await;
        tokio::task::spawn_blocking(move || platform::snapshot(schermo, Some(parte), 1000.0, &finestre, false)).await.ok()?
    }

    /// I nomi che si vedono davvero: un carosello tiene nella pagina anche i video oltre il suo bordo.
    pub async fn in_vista(&self, vista: &Frame, nomi: Vec<String>) -> Vec<String> {
        let pid = vista.window.pid;
        let posti: Vec<(String, Vec<reflexdesk::model::Rect>)> = nomi.into_iter()
            .map(|n| { let dove = vista.targets.iter().filter(|t| t.label.trim() == n).map(|t| t.rect).collect(); (n, dove) }).collect();
        tokio::task::spawn_blocking(move || {
            posti.into_iter().filter(|(_, dove)| dove.iter().any(|r| reflexdesk::platform::uncovered(pid, r))).map(|(n, _)| n).collect()
        }).await.unwrap_or_default()
    }

    /// Il campo con il cursore contiene davvero quelle parole.
    pub async fn nel_campo(&self, pid: u32, testo: &str) -> bool {
        let testo = testo.to_owned();
        tokio::task::spawn_blocking(move || reflexdesk::platform::focused_holds(pid, &testo)).await.unwrap_or(false)
    }

    /// Il cursore sta in un campo di testo della finestra davanti, che non è una password né un terminale.
    pub async fn in_un_campo(&self) -> bool {
        let Some(davanti) = self.finestre().await.into_iter().next() else { return false };
        !guard::private_window(&davanti) && !e_un_terminale(&davanti.app) && tokio::task::spawn_blocking(move || {
            platform::give_focus(&davanti);
            platform::in_field(davanti.pid)
        }).await.unwrap_or(false)
    }

    pub fn pulisci(&self, testo: &str) -> String {
        self.rt.secrets().redactor.display(testo)
    }

    pub async fn davanti(&self) -> Result<Davanti> {
        let device = Arc::clone(&self.rt.device);
        let LaunchInfo { app, title, document, .. } = tokio::task::spawn_blocking(move || device.launch_info_auto()).await??;
        let app = app.chars().filter(|c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}')).collect();
        Ok(Davanti { app, titolo: title, indirizzo: document })
    }

    /// Lo schermo come lo vede il modello: controlli, testo e immagine, senza dati sensibili.
    pub async fn guarda(&self) -> Result<Frame> {
        let da = Instant::now();
        let recente = self.ultimo.lock().is_some_and(|q| q.elapsed() < Duration::from_millis(3500));
        let (mut prima, mut uguali) = (None, 0);
        let mut foto = loop {
            let foto = tokio::time::timeout(Duration::from_secs(5), self.rt.observe(true)).await;
            self.rt.device.release_capture();
            let foto = match foto.context("lo schermo non si lascia leggere")? {
                // Una pagina che si carica cambia titolo proprio mentre la si legge.
                Err(e) if da.elapsed() < Duration::from_secs(3) && e.to_string().contains("changed during capture") => {
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    continue;
                }
                foto => foto?,
            };
            // Paint di Windows 11 appena aperto è tutto bianco: il foglio si riconosce quando ci sono gli strumenti.
            if cfg!(windows) && da.elapsed() < Duration::from_secs(6) && crate::mano::app_da_disegno(&foto.window.app) && self.foglio(&foto).await.is_some_and(|(r, _)| tutta_bianca(&r)) {
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
            // Una pagina appena aperta è ancora vuota o a metà: chi la guarda adesso inventa.
            let ora = crate::elenco::nella_pagina(&foto);
            uguali = if prima.is_some_and(|p: usize| p.abs_diff(ora) <= p / 12) { uguali + 1 } else { 0 };
            let ferma = uguali >= if ora >= 12 { 1 } else { 3 };
            if !reflexdesk::navigation::is_browser(&foto.window.app) || !recente || ferma || da.elapsed() > Duration::from_millis(1800) {
                break foto;
            }
            prima = Some(ora);
            tokio::time::sleep(Duration::from_millis(180)).await;
        };
        tracing::info!("Schermo letto in {} ms: {} controlli, immagine {} KB", da.elapsed().as_millis(), foto.targets.len(), foto.jpeg.len() / 1366);
        ensure!(!foto.restricted && !guard::private_frame(&foto), "la finestra è privata");
        self.rt.secrets().redactor.sanitize(&mut foto, true);
        Ok(foto)
    }
}

/// L'errore del motore come lo direbbe una persona.
pub fn a_parole(errore: &anyhow::Error) -> String {
    let testo = format!("{errore:#}");
    italiano::problema(&testo).unwrap_or_else(|| {
        tracing::warn!("Errore senza traduzione: {testo}");
        "Non ci sono riuscito.".into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_finestra_ancora_bianca_non_e_un_foglio() {
        let r = |x, y, w, h| Rect { x, y, w, h };
        assert!(tutta_bianca(&r(1.0, 4.0, 98.0, 94.0)));
        // Paint vecchio, Paint di Windows 11, Paint a tutto schermo.
        assert!(!tutta_bianca(&r(1.0, 18.0, 75.0, 74.0)) && !tutta_bianca(&r(12.0, 30.0, 75.0, 63.0)) && !tutta_bianca(&r(0.0, 13.0, 100.0, 85.0)));
    }

    #[test]
    fn un_file_si_trova_per_nome() {
        let t = |s: u64| std::time::UNIX_EPOCH + Duration::from_secs(s);
        let file: Vec<_> = [("blender-5.3.1-macos-arm64.dmg", 10), ("Fattura Rossi.pdf", 20), ("fattura_rossi (1).pdf", 30), ("report.pdf", 5), ("report vendite.pdf", 40), ("installa.command", 1)].map(|(n, q)| (PathBuf::from("/x").join(n), t(q))).to_vec();
        let trova = |n: &str| quale_file(n, &file).and_then(|f| f.file_name().map(|n| n.to_string_lossy().into_owned()));
        for (detto, atteso) in [("Blender", Some("blender-5.3.1-macos-arm64.dmg")), ("blender-5.3.1-macos-arm64.dmg", Some("blender-5.3.1-macos-arm64.dmg")), ("report", Some("report.pdf")), ("report.pdf", Some("report.pdf")), ("vendite", Some("report vendite.pdf")),
            ("fattura", Some("fattura_rossi (1).pdf")), ("Fattura Rossi", Some("Fattura Rossi.pdf")), ("contratto", None), ("", None)] {
            assert_eq!(trova(detto).as_deref(), atteso, "{detto}");
        }
        #[cfg(target_os = "macos")]
        assert!(esegue(Path::new("/x/installa.command")) && !esegue(Path::new("/x/blender.dmg")));
        #[cfg(windows)]
        assert!(esegue(Path::new("x/Installa.CMD")) && esegue(Path::new("x/setup.exe")) && !esegue(Path::new("x/blender.iso")) && !esegue(Path::new("x/fattura.pdf")));
    }

    #[test]
    fn a_che_punto_e_il_download() {
        let f = |nome: &str, mega, fa, in_corso| Scaricato { nome: nome.into(), mega, fa: Duration::from_secs(fa), in_corso };
        let secondo = Duration::from_secs(1);
        assert_eq!(a_che_punto(&[], &[], secondo), "La cartella Download è vuota.");
        assert_eq!(a_che_punto(&[], &[f("blender-5.1.0-macos-arm64.dmg", 380.0, 130, false)], secondo), "Non sta scaricando niente. L'ultimo è blender 5.1.0 macos arm64, arrivato 2 minuti fa.");
        assert_eq!(a_che_punto(&[f("Blender.dmg.crdownload", 100.0, 1, true)], &[f("Blender.dmg.crdownload", 112.0, 0, true), f("a.pdf", 1.0, 9, false)], secondo), "Sta scaricando Blender.dmg: è a 112 mega, va a 12 mega al secondo.");
        assert!(a_che_punto(&[], &[f("Non confermato 712345.crdownload", 3.0, 0, true)], secondo).starts_with("Sta scaricando un file: è a 3 mega"));
        assert_eq!([20, 100, 5400, 7200, 100_000, 200_000].map(|s| da_quanto(Duration::from_secs(s))), ["adesso", "2 minuti fa", "2 ore fa", "2 ore fa", "ieri", "3 giorni fa"]);
    }
}
