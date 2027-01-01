// Con le finestre e senza terminale: quello che scrive va nel registro, vedi `sistema::uscita`.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod cervello;
mod decisione;
mod elenco;
mod finestre;
mod italiano;
mod lavori;
mod mano;
mod motore;
mod numeri;
mod prova;
mod regia;
mod rete;
mod ricordi;
mod sistema;
mod storia;
mod tasto;
mod testa;
mod voce;
mod voci;

use anyhow::Result;
use cervello::{Cervello, Squadra};
use regia::Regia;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::{AppHandle, Manager, State};

const MODELLO: &str = "claude-haiku-5-5";

/// L'icona accanto all'orologio.
const ICONA: &str = "ultron";

pub fn dati() -> PathBuf {
    sistema::dati()
}

type Pronta = Arc<OnceLock<Arc<Regia>>>;

// I comandi che danno lavoro alla regia sono «async»: sul filo della finestra i compiti non possono partire.
#[tauri::command]
fn foto(regia: State<'_, Pronta>) -> Value {
    regia.get().map_or_else(|| json!({"tipo": "tutto", "stato": "avvio", "ascolto": false}), |r| r.foto())
}

#[tauri::command(async)]
fn invia(testo: String, regia: State<'_, Pronta>) {
    if let Some(r) = regia.get() {
        r.richiesta(&testo);
    }
}

#[tauri::command(async)]
fn microfono(regia: State<'_, Pronta>) {
    if let Some(r) = regia.get() {
        r.microfono(!r.voce.ascolto.is_listening());
    }
}

#[tauri::command(async)]
fn ferma(regia: State<'_, Pronta>) {
    if let Some(r) = regia.get() {
        r.ferma();
    }
}

/// Dove la capsula riceve il mouse. Tutto il resto della finestra lo lascia passare.
#[tauri::command]
fn zone(valore: Vec<[f64; 4]>) {
    finestre::zone(valore);
}

/// La tastiera torna alla finestra in cui si stava lavorando.
#[tauri::command]
fn restituisci() {
    finestre::restituisci();
}

#[tauri::command]
fn centro(regia: State<'_, Pronta>) -> Value {
    regia.get().map_or_else(|| json!({"collegati": {}, "decisione": "prova", "posta": true, "richieste": [], "compiti": [], "fatti": []}), |r| r.centro())
}

#[tauri::command(async)]
fn dimentica(nome: String, regia: State<'_, Pronta>) {
    if let Some(r) = regia.get() {
        r.dimentica(&nome);
    }
}

#[tauri::command(async)]
fn via_la_storia(regia: State<'_, Pronta>) {
    if let Some(Err(e)) = regia.get().map(|r| r.via_la_storia()) {
        tracing::warn!("La storia non si cancella: {e:#}");
    }
}

#[tauri::command(async)]
fn muta(regia: State<'_, Pronta>) {
    if let Some(r) = regia.get() {
        r.muta();
    }
}

#[tauri::command(async)]
fn ricollega(regia: State<'_, Pronta>) {
    if let Some(r) = regia.get() {
        r.ricollega();
    }
}

/// La pagina dove si ricarica il credito di Google.
#[tauri::command(async)]
fn credito(regia: State<'_, Pronta>) {
    if let Some(r) = regia.get() {
        r.richiesta("Apri https://aistudio.google.com/billing");
    }
}

/// La pagina per scegliere la voce vive per conto suo, perché riaccende Ultron.
#[tauri::command]
fn scegli_voce() {
    apri_a_parte(voci::PAGINA);
}

fn apri_a_parte(quale: &str) {
    let niente = std::process::Stdio::null;
    let aperta = std::env::current_exe().and_then(|io| std::process::Command::new(io).arg(quale).current_dir(sistema::radice()).stdin(niente()).stdout(niente()).stderr(niente()).spawn());
    if let Err(e) = aperta {
        tracing::warn!("{quale} non si apre: {e}");
    }
}

/// La finestra delle chiavi, per conto suo come la pagina delle voci.
#[tauri::command]
fn prepara_ultron() {
    apri_a_parte(voci::PREPARA);
}

#[tauri::command]
fn esci(app: AppHandle) {
    chiudi(&app);
}

/// L'unica uscita. Gli appunti presi in prestito tornano all'utente.
pub fn chiudi(app: &AppHandle) {
    reflexdesk::platform::end_loans();
    #[cfg(target_os = "macos")]
    app.exit(0);
    // Con il modello della voce in memoria, su Windows, si esce da qui. L'icona va tolta prima: resterebbe
    // accanto all'orologio finché non ci passa sopra il mouse.
    #[cfg(not(target_os = "macos"))]
    {
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            drop(a.remove_tray_by_id(ICONA));
            buadive_voice::quit::now(0)
        });
    }
}

#[tauri::command(async)]
fn conferma(si: bool, regia: State<'_, Pronta>) {
    if si {
        // Chi preme «Sì» nella barra poi sposta la mano: non sta prendendo il mouse.
        reflexdesk::platform::expect_moves(2.0);
    }
    if let Some(r) = regia.get() {
        r.conferma(si);
    }
}

async fn avvia(app: AppHandle, pronta: Pronta) -> Result<()> {
    let cartella = dati();
    let squadra = Squadra::nuova(2, MODELLO)?;
    // I modelli in 3D vogliono occhio per le proporzioni: Haiku non ce l'ha.
    let modellista = Squadra::modellista("claude-sonnet-5-6")?;
    let ultron = Cervello::ultron(MODELLO)?;
    let note = std::env::var_os("ULTRON_NOTE").filter(|n| !n.is_empty()).map(PathBuf::from);
    let posta = std::env::var_os("ULTRON_SENZA_POSTA").is_none().then(|| {
        let calendario = std::env::var("ULTRON_CALENDARIO").ok().filter(|c| !c.trim().is_empty());
        Cervello::posta(MODELLO, &std::env::var("ULTRON_POSTA").unwrap_or_default(), calendario.as_deref())
    }).transpose()?;
    let note = note.filter(|n| n.is_dir()).map(|n| Cervello::note(MODELLO, &n)).transpose()?;
    let schermo: regia::Schermo = {
        let app = app.clone();
        Arc::new(move |v: Value| {
            match (v["tipo"].as_str(), v["valore"].as_str()) {
                (Some("stato"), Some(stato)) => finestre::lascia_passare(stato == "agisce"),
                (Some("ascolto"), _) if v["acceso"] == true => finestre::mostra_barra(&app),
                _ => {}
            }
            finestre::manda(&app, v);
        })
    };
    let motore = {
        let pronta = Arc::clone(&pronta);
        motore::Motore::nuovo(&cartella, Arc::clone(&squadra), Arc::new(move |tipo, v| {
            if let Some(r) = pronta.get() {
                r.dal_motore(tipo, v);
            }
        }), tokio::runtime::Handle::current())?
    };
    let (prove, suono) = prova::prepara()?;
    let voce = {
        let (pronta, schermo) = (Arc::clone(&pronta), Arc::clone(&schermo));
        voce::Voce::nuova(&cartella, suono, Arc::new(move |s| {
            match s {
                voce::Suono::Inizia(testo) => schermo(json!({"tipo": "risposta", "testo": testo})),
                voce::Suono::Errore(e) => schermo(json!({"tipo": "avviso", "testo": if e.contains("chiave") { "Manca la chiave di Fish Audio." } else { "Fish Audio non risponde." }})),
                voce::Suono::Finita => {}
            }
            if let Some(r) = pronta.get() {
                r.aggiorna();
            }
        }))
    };
    let regia = Regia::nuova(motore, voce, regia::Teste { ultron, note, posta, giudice: squadra.clone(), modellista: modellista.clone() }, &cartella, Arc::clone(&schermo));
    let _ = pronta.set(Arc::clone(&regia));
    regia.ascolta();
    schermo(regia.foto());
    {
        let regia = Arc::clone(&regia);
        tasto::enable(true);
        tasto::watch(&app, move || regia.tocco());
    }
    {
        let regia = Arc::clone(&regia);
        tokio::spawn(async move { regia.voce.frasi_fisse(dati().join("frasi"), italiano::frasi_fisse()).await });
    }
    tokio::join!(squadra.scalda(), modellista.scalda(), regia.prepara());
    tracing::info!("Pronto. Permessi: {}", regia.motore.permessi());
    if let Some(prove) = prove {
        prove.esegui(regia, app).await;
    }
    Ok(())
}

fn main() {
    if std::env::args().any(|a| a == rete::SERVIZIO) {
        rete::servizio();
        return;
    }
    if std::env::args().any(|a| a == voci::PERMESSI) {
        println!("{}", voci::permessi());
        return;
    }
    if let Some((dove, quale)) = std::env::args().enumerate().find(|(_, a)| a == voci::PAGINA || a == voci::PREPARA) {
        let porta = std::env::args().nth(dove + 1).and_then(|p| p.parse().ok());
        let esito = if quale == voci::PAGINA {
            tauri::async_runtime::block_on(voci::servi(porta))
        } else if porta.is_some() {
            tauri::async_runtime::block_on(async { voci::rispondi(voci::porta(porta).await?, || {}).await })
        } else {
            prepara()
        };
        if let Err(e) = esito {
            sistema::avviso(&format!("La pagina non si apre: {e:#}"));
        }
        return;
    }
    sistema::uscita();
    // Il motore legge da qui la sua cartella. Nessun altro thread è ancora partito.
    unsafe {
        std::env::set_var("HOVER_DATA_DIR", dati());
        // Ultron risponde da note che può citare, mai dagli appunti privati di Claude Code.
        std::env::set_var("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1");
        std::env::set_var("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1");
        let _ = voce::CHIAVE.set(std::env::var("FISH_AUDIO_API_KEY").unwrap_or_default());
        std::env::remove_var("FISH_AUDIO_API_KEY");
        let _ = decisione::CHIAVE.set(std::env::var("GEMINI_API_KEY").ok().filter(|_| !decisione::sceglie_claude()).unwrap_or_default());
        std::env::remove_var("GEMINI_API_KEY");
    }
    tracing_subscriber::fmt().with_ansi(false).with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn,ultron=info".into())).init();
    if let Err(e) = std::fs::create_dir_all(dati()) {
        eprintln!("Non riesco a creare la cartella dei dati: {e}");
        return;
    }
    // Il registro delle azioni non cresce all'infinito: oltre 5 MB si tiene solo l'ultimo.
    let registro = dati().join("actions.jsonl");
    if std::fs::metadata(&registro).is_ok_and(|m| m.len() > 5_000_000) {
        let _ = std::fs::rename(&registro, dati().join("actions.vecchio.jsonl"));
    }
    // Due Ultron insieme si contendono il mouse e il microfono.
    let sola = std::fs::File::create(dati().join("aperto")).and_then(|f| f.try_lock().map(|()| f).map_err(std::io::Error::from));
    let _sola = match sola {
        Ok(f) => f,
        Err(_) => {
            sistema::avviso("Ultron è già aperto.");
            return;
        }
    };
    sistema::registro_da_capo();
    buadive_voice::quit::allow_quit_while_listening();
    let pronta: Pronta = Arc::default();
    let esito = tauri::Builder::default()
        .manage(Arc::clone(&pronta))
        .invoke_handler(tauri::generate_handler![foto, invia, microfono, ferma, conferma, zone, restituisci, centro, dimentica, via_la_storia, muta, ricollega, credito, scegli_voce, prepara_ultron, esci])
        .setup(move |app| {
            // Senza icona nel Dock: solo così la barra sta sopra le app a schermo intero.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            finestre::crea(app.handle())?;
            menu(app.handle(), Arc::clone(&pronta))?;
            {
                let app = app.handle().clone();
                sistema::quando_si_spegne(move || chiudi(&app));
            }
            let h = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = avvia(h.clone(), pronta).await {
                    tracing::error!("Avvio non riuscito: {e:#}");
                    finestre::manda(&h, json!({"tipo": "avviso", "testo": format!("Avvio non riuscito: {e}")}));
                }
            });
            Ok(())
        })
        .run(contesto());
    if let Err(e) = esito {
        eprintln!("Ultron non parte: {e}");
    }
}

/// Le risorse dell'app si possono includere una volta sola.
fn contesto() -> tauri::Context {
    tauri::generate_context!()
}

/// La finestra della prima accensione. Chiudendola finisce, e Ultron acceso da lì resta acceso.
fn prepara() -> Result<()> {
    tauri::Builder::default().setup(|app| {
        let ascolto = tauri::async_runtime::block_on(voci::porta(None))?;
        let porta = ascolto.local_addr()?.port();
        let app_ = app.handle().clone();
        tauri::async_runtime::spawn(voci::rispondi(ascolto, move || app_.exit(0)));
        finestre::prepara(app.handle(), porta)?;
        Ok(())
    }).run(contesto())?;
    Ok(())
}

fn menu(app: &AppHandle, pronta: Pronta) -> Result<()> {
    let voce = |id: &str, testo: &str| MenuItem::with_id(app, id, testo, true, None::<&str>);
    let menu = Menu::with_items(app, &[
        &voce("ascolta", "Ascolta  (\\ due volte)")?,
        &PredefinedMenuItem::separator(app)?,
        &voce("esci", "Esci")?,
    ])?;
    let icona = tauri::tray::TrayIconBuilder::with_id(ICONA).menu(&menu).tooltip("Ultron").on_menu_event(move |app, e| {
        if e.id() == "esci" {
            chiudi(app);
        }
        if e.id() == "ascolta" && let Some(r) = pronta.get() {
            r.tocco();
        }
    });
    // Sul Mac la sagoma prende il colore della barra dei menu. Altrove serve l'icona a colori, e un clic la apre.
    #[cfg(target_os = "macos")]
    let icona = icona.icon_templated(tauri::image::Image::from_bytes(include_bytes!("../icons/menu.png"))?);
    #[cfg(not(target_os = "macos"))]
    let icona = icona.icon(tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?);
    icona.build(app)?;
    let _ = app.get_webview_window("barra");
    Ok(())
}
