//! La capsula sotto la telecamera, con il centro di controllo, e il foglio trasparente su cui si vede che
//! cosa sta per essere cliccato. Stanno sopra a tutto, anche sopra le app a schermo intero, e non rubano il
//! fuoco alla finestra in uso.

use anyhow::Result;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use tauri::utils::config::BackgroundThrottlingPolicy;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as sotto;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as sotto;

/// La finestra è più grande di quello che si vede: la capsula ci cresce dentro senza ridisegnarla.
const LARGA: f64 = 480.0;
const ALTA: f64 = 720.0;
static SEGNI: AtomicBool = AtomicBool::new(false);
/// Mentre il motore clicca, la capsula lascia passare tutto.
static PASSA: AtomicBool = AtomicBool::new(false);
/// Lo schermo coperto dal foglio, con la sua scala: x, y, larghezza, altezza.
static FOGLIO: Mutex<([f64; 4], f64)> = Mutex::new(([0.0; 4], 1.0));
/// I rettangoli che ricevono il mouse, dall'angolo in alto a sinistra della finestra.
static ZONE: Mutex<Vec<[f64; 4]>> = Mutex::new(Vec::new());

/// Lo schermo della capsula.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Misure {
    /// x, y, larghezza e altezza, nelle coordinate del motore.
    schermo: [f64; 4],
    /// Dove sta la telecamera: inizio e larghezza, poi l'altezza come la misura la pagina. Senza telecamera la
    /// larghezza è zero.
    tacca: [f64; 3],
    /// Il bordo a cui si attacca la capsula.
    cima: f64,
    /// Quante unità dello schermo ci sono in una della pagina: uno sul Mac, che conta già in punti.
    scala: f64,
}

pub fn tacca() -> Value {
    let m = sotto::misure();
    json!({"larga": m.tacca[1], "alta": m.tacca[2]})
}

pub fn zone(nuove: Vec<[f64; 4]>) {
    *ZONE.lock() = nuove;
}

pub fn lascia_passare(si: bool) {
    PASSA.store(si, SeqCst);
}

/// La tastiera torna alla finestra in cui si stava lavorando.
pub fn restituisci() {
    sotto::restituisci();
}

/// Centrata sulla telecamera e attaccata al bordo dello schermo. Restituisce il suo angolo.
fn a_posto(barra: &WebviewWindow, segni: &WebviewWindow) -> Result<(f64, f64)> {
    let m = sotto::misure();
    let [x, y, w, h] = m.schermo;
    *FOGLIO.lock() = ([x, y, w, h], m.scala);
    let angolo = (m.tacca[0] + m.tacca[1] / 2.0 - LARGA * m.scala / 2.0).round();
    sotto::metti(barra, [angolo, m.cima, LARGA * m.scala, (ALTA * m.scala).min(y + h - m.cima)])?;
    sotto::metti(segni, [x, y, w, h])?;
    Ok((angolo, m.cima))
}

/// Segue il mouse: la finestra lo riceve solo sopra la capsula, e la pagina sa quando ci passa.
fn segui_il_mouse(app: AppHandle, barra: WebviewWindow, segni: WebviewWindow, mut angolo: (f64, f64)) {
    let (mut prima, mut ferma, mut giri, mut schermo, mut passati) = (-1_i64, true, 0_u32, sotto::misure(), 0);
    loop {
        sotto::guarda_davanti(&barra);
        let mouse = sotto::mouse();
        let (x, y) = ((mouse.0 - angolo.0) / schermo.scala, (mouse.1 - angolo.1) / schermo.scala);
        let zona = ZONE.lock().iter().position(|z| x >= z[0] && x < z[0] + z[2] && y >= z[1] && y < z[1] + z[3]).map_or(-1, |i| i as i64);
        // Il motore apre la finestra per un suo clic e poi la richiude tutta: da lì si riparte.
        let clic = sotto::passaggi();
        let passa = zona < 0 || clic < 0 || PASSA.load(SeqCst);
        if passa != ferma || clic >= 0 && clic != passati {
            ferma = passa;
            passati = if clic < 0 { passati } else { clic };
            sotto::trasparente_al_mouse(&barra, passa);
        }
        if (zona < 0) != (prima < 0) {
            manda(&app, json!({"tipo": "sopra", "zona": zona}));
        }
        prima = zona;
        // Uno schermo collegato o staccato sposta la telecamera.
        giri = giri.wrapping_add(1);
        if giri.is_multiple_of(40) {
            let ora = sotto::misure();
            if ora != schermo {
                schermo = ora;
                if let Ok(nuovo) = a_posto(&barra, &segni) {
                    angolo = nuovo;
                }
                manda(&app, json!({"tipo": "tacca", "tacca": tacca()}));
            }
        }
        // Lontano dalla telecamera basta guardare ogni tanto.
        let vicino = (-80.0..LARGA + 80.0).contains(&x) && (0.0..ALTA).contains(&y);
        std::thread::sleep(std::time::Duration::from_millis(if vicino { 25 } else { 90 }));
    }
}

/// Il rettangolo arriva in coordinate dello schermo e la pagina conta dal suo angolo. Su un altro monitor non
/// si può mostrare.
fn dal_foglio(mut v: Value) -> Value {
    let ([x, y, w, h], scala) = *FOGLIO.lock();
    let r = &mut v["rect"];
    if r.is_object() {
        let n = |k: &str| r[k].as_f64().unwrap_or_default();
        let (a, b) = (n("x") - x, n("y") - y);
        let dentro = w == 0.0 || (0.0..=w).contains(&(a + n("w") / 2.0)) && (0.0..=h).contains(&(b + n("h") / 2.0));
        if dentro {
            let (larga, alta) = (n("w"), n("h"));
            for (k, valore) in [("x", a), ("y", b), ("w", larga), ("h", alta)] {
                r[k] = json!(valore / scala);
            }
        } else {
            *r = Value::Null;
        }
    }
    v
}

fn finestra<'a>(app: &'a AppHandle, nome: &str, pagina: &str) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    WebviewWindowBuilder::new(app, nome, WebviewUrl::App(pagina.into()))
        .title("Ultron")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .visible(sotto::NASCE_VISIBILE)
        .accept_first_mouse(true)
        .background_throttling(BackgroundThrottlingPolicy::Disabled)
        .on_navigation(|url| matches!(url.scheme(), "tauri" | "about") || url.host_str() == Some("tauri.localhost"))
}

pub fn crea(app: &AppHandle) -> Result<()> {
    let barra = finestra(app, "barra", "barra.html").inner_size(LARGA, ALTA).build()?;
    let segni = finestra(app, "segni", "segni.html").inner_size(400.0, 300.0).focusable(false).build()?;
    sotto::prepara(&barra, &segni)?;
    let angolo = a_posto(&barra, &segni)?;
    sotto::davanti(&barra);
    let app = app.clone();
    std::thread::Builder::new().name("mouse".into()).spawn(move || segui_il_mouse(app, barra, segni, angolo))?;
    Ok(())
}

/// La finestra della prima accensione, con la pagina che risponde a questa porta.
pub fn prepara(app: &AppHandle, porta: u16) -> Result<()> {
    let pagina: tauri::Url = format!("http://127.0.0.1:{porta}/avvio").parse()?;
    let nostra = WebviewWindowBuilder::new(app, "prepara", WebviewUrl::External(pagina))
        .title("Ultron")
        .inner_size(1040.0, 656.0)
        .min_inner_size(880.0, 624.0)
        .center()
        .theme(Some(tauri::Theme::Dark))
        .background_color(tauri::window::Color(0x17, 0x18, 0x1b, 0xff))
        .accept_first_mouse(true)
        .background_throttling(BackgroundThrottlingPolicy::Disabled)
        .on_navigation(move |url| url.host_str() == Some("127.0.0.1") && url.port() == Some(porta));
    // La barra del titolo prende il colore della pagina e resta quella del sistema: si sposta e si chiude come le altre.
    #[cfg(target_os = "macos")]
    let nostra = nostra.title_bar_style(tauri::TitleBarStyle::Transparent).hidden_title(true);
    let finestra = nostra.build()?;
    sotto::come_le_altre();
    finestra.set_focus()?;
    Ok(())
}

pub fn mostra_barra(app: &AppHandle) {
    if let Some(barra) = app.get_webview_window("barra") {
        sotto::davanti(&barra);
    }
}

pub fn manda(app: &AppHandle, v: Value) {
    if let Some("bersaglio" | "via") = v["tipo"].as_str() {
        if v["tipo"] == "bersaglio" && !SEGNI.swap(true, SeqCst) && let Some(foglio) = app.get_webview_window("segni") {
            sotto::davanti(&foglio);
        }
        let _ = app.emit_to("segni", "ultron", dal_foglio(v.clone()));
    }
    let _ = app.emit_to("barra", "ultron", &v);
}
