//! Windows.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use tokio::process::Command;
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, HWND, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{FILE_TYPE_UNKNOWN, GetDriveTypeW, GetFileType, GetLogicalDrives};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::{CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForSingleObject};
use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_MENU};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_Videos, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT,
    SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SHGetKnownFolderItem, SHGetKnownFolderPath, SIGDN_NORMALDISPLAY, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, SW_SHOWNORMAL};
use windows::core::{GUID, HSTRING, PCWSTR};

pub const ESPLORA: &str = "File Explorer";
pub const PROGRAMMA: &str = ".exe";
pub const NEL_DISCO: &[&str] = &["exe", "msi"];
pub const IMMAGINE: &str = "iso";
/// Windows lascia venire davanti una finestra nuova solo se la apre l'app in uso: qui può servire una spinta.
pub const VENGONO_DAVANTI: bool = false;
/// Com'è fatto un avvio nella cartella di Ultron.
pub const AVVIO: &str = ".cmd";
pub const PERMESSI: &str = "Impostazioni, Privacy e sicurezza";
pub const SCELTA_DEL_MICROFONO: &str = "Impostazioni, Sistema, Audio";

/// Estensioni che eseguono qualcosa appena le si apre.
pub const ESEGUONO: &[&str] = &[
    "exe", "msi", "msp", "mst", "msix", "msixbundle", "appx", "appxbundle", "appinstaller", "bat", "cmd", "com", "scr", "pif", "cpl", "msc", "ps1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "reg", "inf", "lnk", "url", "application", "appref-ms", "gadget", "chm", "hlp", "sct", "wsc", "xll", "xlam", "wll", "diagcab", "settingcontent-ms", "library-ms", "search-ms", "theme", "rdp", "psm1", "jar", "py", "pyw", "rb", "pl", "sh",
];

pub const DEI_PROGRAMMI: (&str, &[&str]) = ("AppData", &["Roaming", "LocalLow", "Local/BraveSoftware", "Local/Google", "Local/Microsoft", "Local/Mozilla", "Local/Packages", "Local/Temp", "Local/Ultron"]);

pub const AMBIENTE: &[&str] = &["USERPROFILE", "USERNAME", "HOMEDRIVE", "HOMEPATH", "APPDATA", "LOCALAPPDATA", "ProgramData", "ProgramFiles", "SystemRoot", "SystemDrive", "ComSpec", "PATHEXT", "TEMP", "TMP", "LANG"];

/// Il segno sui tasti mandati dal motore: il suo gancio non li scambia per la mano dell'utente.
pub use reflexdesk::platform::TAG as NOSTRO;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Quello che l'app scrive finisce nel registro, aperto da noi.
static NEL_REGISTRO: AtomicBool = AtomicBool::new(false);

fn conosciuta(quale: &GUID) -> Option<PathBuf> {
    unsafe {
        let dove = SHGetKnownFolderPath(quale, KF_FLAG_DEFAULT, None).ok()?;
        let percorso = dove.to_string().ok().filter(|p| !p.is_empty()).map(PathBuf::from);
        CoTaskMemFree(Some(dove.0.cast()));
        percorso
    }
}

fn dall_ambiente(nome: &str) -> Option<PathBuf> {
    std::env::var_os(nome).filter(|v| !v.is_empty()).map(PathBuf::from)
}

pub fn casa() -> Option<PathBuf> {
    dall_ambiente("USERPROFILE").or_else(|| conosciuta(&FOLDERID_Profile))
}

/// Le cartelle dell'utente possono stare altrove: OneDrive si porta via Desktop e Documenti.
pub fn cartella_di_casa(nome: &str) -> Option<PathBuf> {
    let quale = match nome {
        "Downloads" => &FOLDERID_Downloads,
        "Documents" => &FOLDERID_Documents,
        "Desktop" => &FOLDERID_Desktop,
        "Pictures" => &FOLDERID_Pictures,
        "Movies" => &FOLDERID_Videos,
        "Music" => &FOLDERID_Music,
        _ => return casa().map(|c| c.join(nome)),
    };
    conosciuta(quale).or_else(|| casa().map(|c| c.join(if nome == "Movies" { "Videos" } else { nome })))
}

pub fn dati() -> PathBuf {
    dall_ambiente("LOCALAPPDATA").or_else(|| casa().map(|c| c.join("AppData").join("Local"))).unwrap_or_default().join("Ultron")
}

/// Windows lascia cambiare la finestra davanti solo a chi ha ricevuto l'ultimo tasto. Alt con dentro un tasto
/// che non esiste non fa niente nell'app davanti, e da lì il permesso passa a chi sta per aprirsi.
pub fn lascia_venire_davanti() {
    let tasto = |vk: VIRTUAL_KEY, su: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if su { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: NOSTRO } },
    };
    const NIENTE: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
    unsafe {
        SendInput(&[tasto(VK_MENU, false), tasto(NIENTE, false), tasto(NIENTE, true), tasto(VK_MENU, true)], size_of::<INPUT>() as i32);
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
}

/// Il giro di COM che serve alla shell, sul filo che la chiama.
struct Shell(bool);
impl Shell {
    fn apri() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}
impl Drop for Shell {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

/// Apre con il programma che gli spetta, senza passare da un interprete di comandi.
fn esegui(cosa: &std::ffi::OsStr) -> bool {
    let _shell = Shell::apri();
    let (file, dove) = (HSTRING::from(cosa), Path::new(cosa).parent().filter(|p| p.is_absolute()).map(HSTRING::from));
    lascia_venire_davanti();
    let mut dati = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC,
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: dove.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut dati) }.is_ok()
}

/// Con un'installazione Windows torna solo dopo il sì dell'utente alla sua domanda: qui non lo si aspetta.
pub async fn apri(cosa: &Path) -> Result<bool> {
    let cosa = cosa.to_owned();
    match tokio::time::timeout(std::time::Duration::from_millis(1500), tokio::task::spawn_blocking(move || esegui(cosa.as_os_str()))).await {
        Ok(esito) => Ok(esito?),
        Err(_) => Ok(true),
    }
}

/// Il valore scritto nel registro di sistema, se è un testo.
fn nel_registro(dove: HKEY, chiave: &str, nome: Option<&str>) -> Option<String> {
    let (chiave, nome) = (HSTRING::from(chiave), nome.map(HSTRING::from));
    let (mut testo, mut lungo) = ([0u16; 1024], 2048u32);
    let esito = unsafe { RegGetValueW(dove, &chiave, nome.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr())), RRF_RT_REG_SZ, None, Some(testo.as_mut_ptr().cast()), Some(&mut lungo)) };
    (esito == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&testo[..(lungo as usize / 2).saturating_sub(1).min(testo.len())])).filter(|t| !t.is_empty())
}

/// Dove sta Chrome, come l'ha scritto la sua installazione.
pub fn chrome() -> Option<PathBuf> {
    const CHIAVE: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\chrome.exe";
    let scritto = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().filter_map(|r| nel_registro(r, CHIAVE, None)).map(|p| PathBuf::from(p.trim_matches('"')));
    let soliti = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].into_iter().filter_map(dall_ambiente).map(|c| c.join(r"Google\Chrome\Application\chrome.exe"));
    scritto.chain(soliti).find(|p| p.is_file())
}

/// Il nome vero di un'app installata, chiamata come la chiama l'utente. Chrome il motore lo conosce sempre per
/// nome, anche dove non c'è, e allora tocca a un altro browser.
pub fn installata(nome: &str) -> Option<String> {
    reflexdesk::navigation::installed_application(nome).filter(|vero| cfg!(test) || vero != "Google Chrome" || chrome().is_some())
}

/// Apre un indirizzo o una pagina salvata in Chrome. Senza Chrome decide Windows.
pub fn apri_nel_browser(pagina: &std::ffi::OsStr) -> Result<()> {
    let Some(chrome) = chrome() else {
        let pagina = pagina.to_owned();
        anyhow::ensure!(std::thread::spawn(move || esegui(&pagina)).join().unwrap_or(false), "non riesco ad aprire la pagina");
        return Ok(());
    };
    lascia_venire_davanti();
    std::process::Command::new(chrome).arg(pagina).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().context("non riesco ad aprire la pagina")?;
    Ok(())
}

/// Qui un programma scaricato è quasi sempre un'installazione: la sua finestra non porta il nome del file.
pub fn e_una_app(_: &Path) -> bool {
    false
}

pub fn installa(file: &Path) -> bool {
    file.extension().and_then(|e| e.to_str()).is_some_and(|e| ["exe", "msi", "msix", "msixbundle", "appx", "appxbundle", "appinstaller"].contains(&e.to_lowercase().as_str()))
}

/// I dischi appena aperti: le immagini ISO, che Windows presenta come CD, e le chiavette. Quelli di rete no,
/// perché uno scollegato tiene fermi per molti secondi.
pub fn dischi() -> Vec<PathBuf> {
    const CHIAVETTA: u32 = 2;
    const CD: u32 = 5;
    let presenti = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|n| presenti & (1 << n) != 0).map(|n| format!("{}:\\", char::from(b'A' + n)))
        .filter(|d| [CHIAVETTA, CD].contains(&unsafe { GetDriveTypeW(&HSTRING::from(d.as_str())) })).map(PathBuf::from).collect()
}

/// Il giorno, con il lunedì a zero, e l'ora di adesso in un fuso orario.
pub async fn ora(fuso: &str) -> Option<(usize, String)> {
    let leggi = || -> windows::core::Result<(usize, String)> {
        let c = windows::Globalization::Calendar::new()?;
        c.ChangeTimeZone(&HSTRING::from(fuso))?;
        c.ChangeClock(&HSTRING::from("24HourClock"))?;
        c.SetToNow()?;
        // Per Windows la settimana comincia di domenica.
        Ok(((c.DayOfWeek()?.0 + 6) as usize % 7, format!("{:02}:{:02}", c.Hour()?, c.Minute()?)))
    };
    leggi().ok()
}

/// I nomi delle app nel menu Start, comprese quelle dello Store.
pub fn app_installate() -> Vec<String> {
    std::thread::spawn(|| {
        let _shell = Shell::apri();
        let leggi = || -> windows::core::Result<Vec<String>> {
            let mut nomi = Vec::new();
            unsafe {
                let tutte: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
                let giro: IEnumShellItems = tutte.BindToHandler(None, &BHID_EnumItems)?;
                let mut una = [None];
                while nomi.len() < 600 && giro.Next(&mut una, None).is_ok() {
                    let Some(app) = una[0].take() else { break };
                    let Ok(nome) = app.GetDisplayName(SIGDN_NORMALDISPLAY) else { continue };
                    if let Ok(testo) = nome.to_string() {
                        nomi.push(testo);
                    }
                    CoTaskMemFree(Some(nome.0.cast()));
                }
            }
            Ok(nomi)
        };
        leggi().unwrap_or_default()
    }).join().unwrap_or_default().into_iter().filter(|n| !["Uninstall", "Disinstalla", "README", "Readme"].iter().any(|v| n.starts_with(v))).collect()
}

/// Il file JavaScript che sta dietro al comando di npm: `"%dp0%\node_modules\firecrawl-cli\dist\index.js"`.
fn dietro_al_comando(scritto: &str) -> Option<&str> {
    scritto.split('"').filter_map(|p| p.strip_prefix(r"%dp0%\").or_else(|| p.strip_prefix(r"%~dp0\"))).find(|p| [".js", ".mjs", ".cjs"].iter().any(|e| p.ends_with(e)))
}

/// Node e il programma di Firecrawl, che è un file JavaScript.
pub fn firecrawl() -> Option<(PathBuf, PathBuf)> {
    let strade: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    let di_npm = dall_ambiente("APPDATA").map(|c| c.join("npm"));
    let cli = strade.iter().cloned().chain(di_npm).find_map(|c| {
        let scritto = std::fs::read_to_string(c.join("firecrawl.cmd")).ok()?;
        Some(c.join(dietro_al_comando(&scritto)?)).filter(|f| f.is_file())
    })?;
    let soliti = [("ProgramFiles", r"nodejs"), ("LOCALAPPDATA", r"Programs\nodejs"), ("APPDATA", r"fnm\aliases\default"), ("ProgramFiles", r"Volta")].into_iter().filter_map(|(radice, c)| Some(dall_ambiente(radice)?.join(c)));
    let node = strade.iter().cloned().chain(soliti).map(|c| c.join("node.exe")).find(|f| f.is_file())?;
    Some((node, cli))
}

/// Un programma che lavora senza aprire la sua finestra nera.
pub fn nascosto(comando: &mut Command) -> &mut Command {
    comando.creation_flags(CREATE_NO_WINDOW)
}

pub fn a_riga_di_comando(comando: &str) -> Command {
    let mut c = Command::new("powershell.exe");
    c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", comando]);
    nascosto(&mut c);
    c
}

/// Un comando fra quelli che si aprono con un doppio clic nella cartella di Ultron, senza la finestra nera.
pub fn avvio(nome: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let radice = super::radice();
    let mut c = std::process::Command::new(radice.join(nome));
    c.current_dir(radice).creation_flags(CREATE_NO_WINDOW);
    c
}

/// L'Ultron aperto tiene chiuso il suo file.
pub fn acceso() -> bool {
    std::fs::File::open(dati().join("aperto")).is_ok_and(|f| matches!(f.try_lock_shared(), Err(std::fs::TryLockError::WouldBlock)))
}

/// Il campanello di chi vuole chiudere Ultron: uno solo per chi ha fatto accesso al computer.
const SPEGNITI: PCWSTR = windows::core::w!("Local\\UltronSpegniti");

/// Chiede a Ultron di chiudersi.
pub fn spegni() {
    unsafe {
        if let Ok(campanello) = OpenEventW(EVENT_MODIFY_STATE, false, SPEGNITI) {
            let _ = SetEvent(campanello);
            let _ = CloseHandle(campanello);
        }
    }
}

pub fn quando_si_spegne(fai: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name("campanello".into()).spawn(move || unsafe {
        match CreateEventW(None, false, false, SPEGNITI) {
            Ok(campanello) => {
                if WaitForSingleObject(campanello, INFINITE) == WAIT_OBJECT_0 {
                    fai();
                }
            }
            Err(e) => tracing::warn!("Ultron si chiude solo a mano: {e}"),
        }
    });
}

/// Windows dà da solo lettura dello schermo e comandi. Il microfono l'utente può averlo chiuso, per tutti o
/// per le app che non vengono dallo Store.
pub fn mancano(_: &reflexdesk::model::Permissions) -> Vec<&'static str> {
    const MICROFONO: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
    let non_impacchettate = format!(r"{MICROFONO}\NonPackaged");
    let chiuso = [(HKEY_LOCAL_MACHINE, MICROFONO), (HKEY_CURRENT_USER, MICROFONO), (HKEY_CURRENT_USER, non_impacchettate.as_str())].into_iter().any(|(r, c)| nel_registro(r, c, Some("Value")).is_some_and(|v| v == "Deny"));
    if chiuso { vec!["Microfono"] } else { Vec::new() }
}

/// Un'app con le finestre non ha dove scrivere. Chi la lancia da un terminale e vuole leggere lì mette
/// ULTRON_TERMINALE=1. Altrimenti si scrive in coda al registro, come fa sul Mac «Avvia Ultron.command».
pub fn uscita() {
    use std::os::windows::io::IntoRawHandle;
    unsafe {
        let buona = |quale| GetStdHandle(quale).is_ok_and(|h| !h.is_invalid() && !h.0.is_null() && GetFileType(h) != FILE_TYPE_UNKNOWN);
        if buona(STD_OUTPUT_HANDLE) || buona(STD_ERROR_HANDLE) {
            return;
        }
        let a_terminale = std::env::var_os("ULTRON_TERMINALE").is_some_and(|v| v == "1") && AttachConsole(ATTACH_PARENT_PROCESS).is_ok();
        let file = if a_terminale {
            std::fs::OpenOptions::new().read(true).write(true).open("CONOUT$")
        } else {
            let _ = std::fs::create_dir_all(dati());
            std::fs::OpenOptions::new().append(true).create(true).open(dati().join("ultron.log"))
        };
        if let Ok(file) = file {
            // Resta aperto finché l'app è accesa.
            let manico = HANDLE(file.into_raw_handle());
            let _ = SetStdHandle(STD_OUTPUT_HANDLE, manico);
            let _ = SetStdHandle(STD_ERROR_HANDLE, manico);
            NEL_REGISTRO.store(!a_terminale, SeqCst);
        }
    }
}

/// Un registro per accensione. Si chiama quando è sicuro che non c'è un altro Ultron che ci scrive.
pub fn registro_da_capo() {
    if NEL_REGISTRO.load(SeqCst) {
        let _ = std::fs::OpenOptions::new().write(true).open(dati().join("ultron.log")).and_then(|f| f.set_len(0));
    }
}

/// Un avviso in una finestra, per quando non c'è ancora la barra.
pub fn avviso(testo: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_SETFOREGROUND, MessageBoxW};
    unsafe { MessageBoxW(None::<HWND>, &HSTRING::from(testo), &HSTRING::from("Ultron"), MB_ICONINFORMATION | MB_SETFOREGROUND) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn il_comando_di_npm_porta_al_suo_file() {
        let npm = "@ECHO off\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\firecrawl-cli\\dist\\index.js\" %*\r\n";
        assert_eq!(dietro_al_comando(npm), Some(r"node_modules\firecrawl-cli\dist\index.js"));
        assert_eq!(dietro_al_comando("@\"%~dp0\\global\\5\\x.mjs\" %*"), Some(r"global\5\x.mjs"));
        assert_eq!(dietro_al_comando("\"%dp0%\\node.exe\""), None);
    }

    #[tokio::test]
    async fn l_ora_nel_mondo_si_legge() {
        for fuso in ["Asia/Tokyo", "America/Argentina/Buenos_Aires", "Atlantic/Canary"] {
            let (giorno, ora) = ora(fuso).await.unwrap_or_else(|| panic!("{fuso}"));
            assert!(giorno < 7 && ora.len() == 5 && ora.as_bytes()[2] == b':', "{fuso}: {giorno} {ora}");
        }
        assert!(ora("Luna/Mare").await.is_none());
    }

    #[test]
    fn i_dati_hanno_un_posto_e_il_disco_fisso_non_e_appena_aperto() {
        assert!(dati().is_absolute() && dati().ends_with("Ultron"));
        assert!(dischi().iter().all(|d| d != Path::new("C:\\")));
    }
}
