//! La capsula sotto la telecamera, con il centro di controllo, e il foglio trasparente su cui si vede che
//! cosa sta per essere cliccato. Stanno sopra a tutto, anche sopra le app a schermo intero, e non rubano il
//! fuoco alla finestra in uso.

use anyhow::Result;
use objc2::msg_send;
use objc2::runtime::AnyObject;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use tauri::utils::config::BackgroundThrottlingPolicy;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// La finestra è più grande di quello che si vede: la capsula ci cresce dentro senza ridisegnarla.
const LARGA: f64 = 480.0;
const ALTA: f64 = 720.0;
static SEGNI: AtomicBool = AtomicBool::new(false);
/// Mentre il motore clicca, la capsula lascia passare tutto.
static PASSA: AtomicBool = AtomicBool::new(false);
/// Lo schermo coperto dal foglio: x, y, larghezza, altezza.
static FOGLIO: Mutex<[f64; 4]> = Mutex::new([0.0; 4]);
/// I rettangoli che ricevono il mouse, dall'angolo in alto a sinistra della finestra.
static ZONE: Mutex<Vec<[f64; 4]>> = Mutex::new(Vec::new());

unsafe extern "C" {
    fn rd_track_widget(finestra: *mut std::ffi::c_void);
    fn rd_track_overlay(finestra: *mut std::ffi::c_void);
    fn rd_notch(misure: *mut f64);
    fn rd_place(finestra: *mut std::ffi::c_void, x: f64, y: f64, w: f64, h: f64);
    fn rd_mouse_place(punto: *mut f64);
    fn rd_letting() -> i32;
}

/// Lo schermo con la telecamera e il posto che occupa: x, y, larghezza e altezza dello schermo, poi
/// inizio, larghezza e altezza della telecamera.
fn misure() -> [f64; 7] {
    let mut m = [0.0; 7];
    unsafe { rd_notch(m.as_mut_ptr()) };
    m
}

pub fn tacca() -> Value {
    let m = misure();
    json!({"larga": m[5], "alta": m[6]})
}

pub fn zone(nuove: Vec<[f64; 4]>) {
    *ZONE.lock() = nuove;
}

pub fn lascia_passare(si: bool) {
    PASSA.store(si, SeqCst);
}

/// Centrata sulla telecamera e attaccata al bordo dello schermo. Restituisce il suo angolo.
fn a_posto(barra: &WebviewWindow, segni: &WebviewWindow) -> Result<(f64, f64)> {
    let m = misure();
    *FOGLIO.lock() = [m[0], m[1], m[2], m[3]];
    let x = (m[4] + m[5] / 2.0 - LARGA / 2.0).round();
    unsafe {
        rd_place(barra.ns_window()?, x, m[1], LARGA, ALTA.min(m[3]));
        rd_place(segni.ns_window()?, m[0], m[1], m[2], m[3]);
    }
    Ok((x, m[1]))
}

/// Segue il mouse: la finestra lo riceve solo sopra la capsula, e la pagina sa quando ci passa.
fn segui_il_mouse(app: AppHandle, barra: WebviewWindow, segni: WebviewWindow, mut angolo: (f64, f64)) {
    let (mut prima, mut ferma, mut giri, mut schermo, mut passati) = (-1_i64, true, 0_u32, misure(), 0);
    loop {
        let mut p = [0.0; 2];
        unsafe { rd_mouse_place(p.as_mut_ptr()) };
        let (x, y) = (p[0] - angolo.0, p[1] - angolo.1);
        let zona = ZONE.lock().iter().position(|z| x >= z[0] && x < z[0] + z[2] && y >= z[1] && y < z[1] + z[3]).map_or(-1, |i| i as i64);
        // Il motore apre la finestra per un suo clic e poi la richiude tutta: da lì si riparte.
        let clic = unsafe { rd_letting() };
        let passa = zona < 0 || clic < 0 || PASSA.load(SeqCst);
        if passa != ferma || clic >= 0 && clic != passati {
            ferma = passa;
            passati = if clic < 0 { passati } else { clic };
            let _ = barra.set_ignore_cursor_events(passa);
        }
        if (zona < 0) != (prima < 0) {
            manda(&app, json!({"tipo": "sopra", "zona": zona}));
        }
        prima = zona;
        // Uno schermo collegato o staccato sposta la telecamera.
        giri = giri.wrapping_add(1);
        if giri.is_multiple_of(40) {
            let ora = misure();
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
    let [x, y, w, h] = *FOGLIO.lock();
    let r = &mut v["rect"];
    if r.is_object() {
        let n = |k: &str| r[k].as_f64().unwrap_or_default();
        let (a, b) = (n("x") - x, n("y") - y);
        let dentro = w == 0.0 || (0.0..=w).contains(&(a + n("w") / 2.0)) && (0.0..=h).contains(&(b + n("h") / 2.0));
        if dentro {
            (r["x"], r["y"]) = (json!(a), json!(b));
        } else {
            *r = Value::Null;
        }
    }
    v
}

fn sopra_tutto(finestra: &WebviewWindow, livello: isize) -> Result<()> {
    let ns = finestra.ns_window()?.cast::<AnyObject>();
    // Tutte le scrivanie, ferma quando cambiano, ammessa accanto allo schermo intero, fuori dal giro di Comando-`.
    let comportamento: usize = 1 | (1 << 4) | (1 << 6) | (1 << 8);
    unsafe {
        let _: () = msg_send![ns, setCollectionBehavior: comportamento];
        let _: () = msg_send![ns, setLevel: livello];
    }
    Ok(())
}

fn davanti(finestra: &WebviewWindow) {
    if let Ok(ns) = finestra.ns_window() {
        let ns = ns as usize;
        let _ = finestra.run_on_main_thread(move || unsafe {
            let _: () = msg_send![ns as *mut AnyObject, orderFrontRegardless];
        });
    }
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
        .visible(false)
        .accept_first_mouse(true)
        .background_throttling(BackgroundThrottlingPolicy::Disabled)
        .on_navigation(|url| matches!(url.scheme(), "tauri" | "about") || url.host_str() == Some("tauri.localhost"))
}

pub fn crea(app: &AppHandle) -> Result<()> {
    let barra = finestra(app, "barra", "barra.html").inner_size(LARGA, ALTA).build()?;
    let segni = finestra(app, "segni", "segni.html").inner_size(400.0, 300.0).focusable(false).build()?;
    segni.set_ignore_cursor_events(true)?;
    barra.set_ignore_cursor_events(true)?;
    // Il motore deve sapere quali finestre sono nostre, per non leggerle e non cliccarle.
    unsafe {
        rd_track_widget(barra.ns_window()?);
        rd_track_overlay(segni.ns_window()?);
    }
    sopra_tutto(&barra, 26)?;
    sopra_tutto(&segni, 24)?;
    let angolo = a_posto(&barra, &segni)?;
    davanti(&barra);
    let app = app.clone();
    std::thread::Builder::new().name("mouse".into()).spawn(move || segui_il_mouse(app, barra, segni, angolo))?;
    Ok(())
}

pub fn mostra_barra(app: &AppHandle) {
    if let Some(barra) = app.get_webview_window("barra") {
        davanti(&barra);
    }
}

pub fn manda(app: &AppHandle, v: Value) {
    if let Some("bersaglio" | "via") = v["tipo"].as_str() {
        if v["tipo"] == "bersaglio" && !SEGNI.swap(true, SeqCst) && let Some(foglio) = app.get_webview_window("segni") {
            davanti(&foglio);
        }
        let _ = app.emit_to("segni", "ultron", dal_foglio(v.clone()));
    }
    let _ = app.emit_to("barra", "ultron", &v);
}
