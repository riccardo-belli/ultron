//! Le finestre su Windows. Stili e posizione si cambiano da qui e mai con le funzioni di Tauri: quelle
//! riscrivono gli stili dai loro appunti, e la capsula tornerebbe fra le finestre di Alt+Tab o si
//! prenderebbe il fuoco.

use super::Misure;
use anyhow::Result;
use std::sync::atomic::{AtomicIsize, Ordering::SeqCst};
use tauri::WebviewWindow;
use windows::Win32::Foundation::{HANDLE, HWND, POINT};
use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, HWND_TOPMOST, IsWindow, SET_WINDOW_POS_FLAGS, SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
    SWP_SHOWWINDOW, SetForegroundWindow, SetPropW, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, WDA_EXCLUDEFROMCAPTURE, WINDOW_EX_STYLE, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};
use windows::core::w;

/// Una finestra mostrata più tardi prende il fuoco a quella in uso: queste nascono già in vista, vuote.
pub const NASCE_VISIBILE: bool = true;
/// Senza telecamera resta una linguetta, più bassa che sul Mac: qui in alto ci sono le schede delle finestre.
const LINGUETTA: f64 = 24.0;
/// La finestra davanti prima della nostra.
static PRIMA: AtomicIsize = AtomicIsize::new(0);
static BARRA: AtomicIsize = AtomicIsize::new(0);

/// Lo schermo principale, in pixel veri.
pub fn misure() -> Misure {
    unsafe {
        let schermo = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(schermo, &mut info);
        let (mut dpi, mut altri) = (96, 96);
        let _ = GetDpiForMonitor(schermo, MDT_EFFECTIVE_DPI, &mut dpi, &mut altri);
        let (m, libero) = (info.rcMonitor, info.rcWork);
        let [x, y, w, h] = [m.left, m.top, m.right - m.left, m.bottom - m.top].map(f64::from);
        Misure { schermo: [x, y, w, h], tacca: [x + w / 2.0, 0.0, LINGUETTA], cima: f64::from(libero.top), scala: f64::from(dpi.max(96)) / 96.0 }
    }
}

fn sposta(h: HWND, [x, y, w, a]: [i32; 4], come: SET_WINDOW_POS_FLAGS) -> windows::core::Result<()> {
    // Il filo del mouse non aspetta quello della finestra.
    unsafe { SetWindowPos(h, Some(HWND_TOPMOST), x, y, w, a, come | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS) }
}

pub fn metti(finestra: &WebviewWindow, dove: [f64; 4]) -> Result<()> {
    Ok(sposta(finestra.hwnd()?, dove.map(|v| v.round() as i32), SET_WINDOW_POS_FLAGS(0))?)
}

pub fn mouse() -> (f64, f64) {
    let mut p = POINT::default();
    // Sulla schermata di blocco non si legge: il mouse è lontano da tutto.
    if unsafe { GetCursorPos(&mut p) }.is_err() {
        return (-1e6, -1e6);
    }
    (p.x.into(), p.y.into())
}

/// Negativo mentre il motore fa passare un suo clic, poi quanti ne ha fatti passare.
pub fn passaggi() -> i32 {
    reflexdesk::platform::letting()
}

fn stile(h: HWND, metti: WINDOW_EX_STYLE, togli: WINDOW_EX_STYLE) {
    unsafe {
        let ora = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let nuovo = ora & !(togli.0 as isize) | metti.0 as isize;
        if nuovo != ora {
            SetWindowLongPtrW(h, GWL_EXSTYLE, nuovo);
        }
    }
}

const PASSA: WINDOW_EX_STYLE = WINDOW_EX_STYLE(WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0);

pub fn trasparente_al_mouse(finestra: &WebviewWindow, si: bool) {
    if let Ok(h) = finestra.hwnd() {
        let niente = WINDOW_EX_STYLE(0);
        stile(h, if si { PASSA } else { niente }, if si { niente } else { PASSA });
    }
}

pub fn prepara(barra: &WebviewWindow, segni: &WebviewWindow) -> Result<()> {
    let (b, s) = (barra.hwnd()?, segni.hwnd()?);
    stile(b, PASSA | WS_EX_TOOLWINDOW, WS_EX_APPWINDOW);
    stile(s, PASSA | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, WS_EX_APPWINDOW);
    for h in [b, s] {
        // Windows 11 arrotonda e contorna ogni finestra, anche questa che è vuota.
        let attributo = |quale: DWMWINDOWATTRIBUTE, valore: u32| {
            let _ = unsafe { DwmSetWindowAttribute(h, quale, (&raw const valore).cast(), size_of::<u32>() as u32) };
        };
        attributo(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND.0 as u32);
        attributo(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE);
        unsafe {
            // Un foglio grande come lo schermo non è un'app a schermo intero: la barra delle applicazioni resta.
            let _ = SetPropW(h, w!("NonRudeHWND"), Some(HANDLE(std::ptr::without_provenance_mut(1))));
            // Le foto dello schermo che il motore legge non devono contenere la capsula e i segni. Escono così
            // anche dalle registrazioni: chi vuole farli vedere in un video mette ULTRON_SI_VEDE=1.
            if std::env::var_os("ULTRON_SI_VEDE").is_none_or(|v| v != "1") && let Err(e) = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE) {
                tracing::warn!("La capsula resta nelle foto dello schermo: {e}");
            }
        }
        sposta(h, [0; 4], SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED)?;
    }
    BARRA.store(b.0 as isize, SeqCst);
    // Il motore deve sapere quali finestre sono nostre, per non leggerle e non cliccarle.
    reflexdesk::platform::track_widget(b.0 as isize);
    reflexdesk::platform::track_overlay(s.0 as isize);
    Ok(())
}

pub fn davanti(finestra: &WebviewWindow) {
    if let Ok(h) = finestra.hwnd() {
        let _ = sposta(h, [0; 4], SWP_NOMOVE | SWP_NOSIZE);
    }
}

/// Tiene a mente la finestra in uso. Quando cambia, la capsula torna sopra: anche altre finestre stanno
/// sopra a tutto, e vince l'ultima arrivata.
pub fn guarda_davanti(barra: &WebviewWindow) {
    let ora = unsafe { GetForegroundWindow() }.0 as isize;
    if ora != 0 && ora != BARRA.load(SeqCst) && PRIMA.swap(ora, SeqCst) != ora {
        davanti(barra);
    }
}

/// Ridà la tastiera alla finestra di prima, se adesso ce l'ha la capsula.
pub fn restituisci() {
    let prima = HWND(PRIMA.load(SeqCst) as *mut _);
    unsafe {
        if GetForegroundWindow().0 as isize == BARRA.load(SeqCst) && IsWindow(Some(prima)).as_bool() {
            let _ = SetForegroundWindow(prima);
        }
    }
}

/// Qui l'icona è già quella del programma.
pub fn come_le_altre() {}
