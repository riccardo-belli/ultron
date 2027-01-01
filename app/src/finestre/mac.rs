//! Le finestre sul Mac.

use super::Misure;
use anyhow::Result;
use objc2::msg_send;
use objc2::runtime::AnyObject;
use tauri::WebviewWindow;

/// Si mostrano quando sono al loro posto.
pub const NASCE_VISIBILE: bool = false;

unsafe extern "C" {
    fn rd_track_widget(finestra: *mut std::ffi::c_void);
    fn rd_track_overlay(finestra: *mut std::ffi::c_void);
    fn rd_notch(misure: *mut f64);
    fn rd_place(finestra: *mut std::ffi::c_void, x: f64, y: f64, w: f64, h: f64);
    fn rd_mouse_place(punto: *mut f64);
    fn rd_letting() -> i32;
}

/// Lo schermo con la telecamera e il posto che occupa.
pub fn misure() -> Misure {
    let mut m = [0.0; 7];
    unsafe { rd_notch(m.as_mut_ptr()) };
    Misure { schermo: [m[0], m[1], m[2], m[3]], tacca: [m[4], m[5], m[6]], cima: m[1], scala: 1.0 }
}

pub fn metti(finestra: &WebviewWindow, [x, y, w, h]: [f64; 4]) -> Result<()> {
    unsafe { rd_place(finestra.ns_window()?, x, y, w, h) };
    Ok(())
}

pub fn mouse() -> (f64, f64) {
    let mut p = [0.0; 2];
    unsafe { rd_mouse_place(p.as_mut_ptr()) };
    (p[0], p[1])
}

/// Negativo mentre il motore fa passare un suo clic, poi quanti ne ha fatti passare.
pub fn passaggi() -> i32 {
    unsafe { rd_letting() }
}

pub fn trasparente_al_mouse(finestra: &WebviewWindow, si: bool) {
    let _ = finestra.set_ignore_cursor_events(si);
}

/// Un programma lanciato dal Terminale non ha un'icona sua: gliela diamo qui.
pub fn come_le_altre() {
    let icona = include_bytes!("../../icons/icon.png");
    unsafe {
        let dati: *mut AnyObject = msg_send![objc2::class!(NSData), dataWithBytes: icona.as_ptr().cast::<std::ffi::c_void>(), length: icona.len()];
        let immagine: *mut AnyObject = msg_send![objc2::class!(NSImage), alloc];
        let immagine: *mut AnyObject = msg_send![immagine, initWithData: dati];
        let app: *mut AnyObject = msg_send![objc2::class!(NSApplication), sharedApplication];
        if !immagine.is_null() {
            let _: () = msg_send![app, setApplicationIconImage: immagine];
        }
    }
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

pub fn prepara(barra: &WebviewWindow, segni: &WebviewWindow) -> Result<()> {
    segni.set_ignore_cursor_events(true)?;
    barra.set_ignore_cursor_events(true)?;
    // Il motore deve sapere quali finestre sono nostre, per non leggerle e non cliccarle.
    unsafe {
        rd_track_widget(barra.ns_window()?);
        rd_track_overlay(segni.ns_window()?);
    }
    sopra_tutto(barra, 26)?;
    sopra_tutto(segni, 24)
}

pub fn davanti(finestra: &WebviewWindow) {
    if let Ok(ns) = finestra.ns_window() {
        let ns = ns as usize;
        let _ = finestra.run_on_main_thread(move || unsafe {
            let _: () = msg_send![ns as *mut AnyObject, orderFrontRegardless];
        });
    }
}

/// Sul Mac la finestra in uso la sa il motore.
pub fn guarda_davanti(_: &WebviewWindow) {}

pub fn restituisci() {}
