//! Which windows are open, what their apps are called, and how an app is started.
use super::*;
use ::windows::Win32::{
    Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
    UI::Shell::{
        BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHGetKnownFolderItem,
        KF_FLAG_DEFAULT, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
    },
};
use ::windows::core::BOOL;
use std::{collections::HashMap, sync::Mutex};

/// Program, the name the rest of the code knows it by, and the other names a person may use.
const KNOWN: &[(&str, &str, &[&str])] = &[
    ("chrome", "Google Chrome", &["chrome"]),
    ("msedge", "Microsoft Edge", &["edge"]),
    ("brave", "Brave Browser", &["brave"]),
    ("firefox", "Firefox", &["mozilla firefox"]),
    ("opera", "Opera", &[]),
    ("vivaldi", "Vivaldi", &[]),
    ("arc", "Arc", &[]),
    ("zen", "Zen", &[]),
    ("mspaint", "Paint", &["microsoft paint"]),
    ("notepad", "Notepad", &["blocco note", "textedit"]),
    ("explorer", "File Explorer", &["esplora file", "esplora risorse", "windows explorer", "finder"]),
    ("calc", "Calculator", &["calcolatrice"]),
    ("calculatorapp", "Calculator", &[]),
    ("win32calc", "Calculator", &[]),
    ("systemsettings", "System Settings", &["settings", "impostazioni", "impostazioni di sistema"]),
    ("windowsterminal", "Windows Terminal", &["terminal", "terminale", "terminale windows"]),
    ("taskmgr", "Task Manager", &["gestione attività", "activity monitor"]),
    ("snippingtool", "Snipping Tool", &["strumento di cattura"]),
    ("winword", "Microsoft Word", &["word"]),
    ("excel", "Microsoft Excel", &["excel"]),
    ("powerpnt", "Microsoft PowerPoint", &["powerpoint"]),
    ("onenote", "Microsoft OneNote", &["onenote"]),
    ("outlook", "Microsoft Outlook", &["outlook"]),
    ("olk", "Microsoft Outlook", &[]),
    ("ms-teams", "Microsoft Teams", &["teams"]),
    ("code", "Visual Studio Code", &["vs code", "vscode"]),
    ("blender", "Blender", &[]),
    ("spotify", "Spotify", &[]),
    ("whatsapp", "WhatsApp", &[]),
    ("whatsapp.root", "WhatsApp", &[]),
    ("telegram", "Telegram", &["telegram desktop"]),
    ("discord", "Discord", &[]),
    ("slack", "Slack", &[]),
    ("zoom", "zoom.us", &["zoom", "zoom workplace"]),
    ("obs64", "OBS", &["obs studio"]),
    ("vlc", "VLC", &["vlc media player"]),
    ("photos", "Photos", &["foto"]),
];
/// What the system draws for itself: the desktop, the taskbar, Start, tooltips, menus.
const SHELL: &[&str] = &[
    "Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland", "XamlExplorerHostIslandWindow", "ForegroundStaging",
    "MultitaskingViewFrame", "Windows.UI.Core.CoreWindow", "tooltips_class32", "#32768", "SysShadow",
    "IME", "MSCTFIME UI", "Windows.UI.Composition.DesktopWindowContentBridge", "Xaml_WindowedPopupClass",
    "Microsoft.UI.Content.PopupWindowSiteBridge", "PseudoConsoleWindow",
];

pub(super) unsafe fn class(w: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = GetClassNameW(w, &mut buf);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}
pub(super) unsafe fn title(w: HWND) -> String {
    let mut buf = [0u16; 1024];
    let n = GetWindowTextW(w, &mut buf);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}
pub(super) unsafe fn raw_pid(w: HWND) -> u32 {
    let mut p = 0;
    GetWindowThreadProcessId(w, Some(&mut p));
    p
}
pub(super) unsafe fn program(process: u32) -> String {
    let mut buf = [0u16; 2048];
    let mut len = buf.len() as u32;
    let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else {
        return String::new();
    };
    let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
    let _ = CloseHandle(h);
    if ok.is_ok() { String::from_utf16_lossy(&buf[..len as usize]) } else { String::new() }
}
fn stem(path: &str) -> String {
    let file = path.rsplit('\\').next().unwrap_or(path).to_lowercase();
    file.strip_suffix(".exe").map(str::to_owned).unwrap_or(file)
}
/// The process that owns what is in the window. The apps of the Store all sit in the frame of one process.
pub(super) unsafe fn pid(w: HWND) -> u32 {
    let outer = raw_pid(w);
    if class(w) != "ApplicationFrameWindow" {
        return outer;
    }
    struct Inside { outer: u32, found: u32 }
    unsafe extern "system" fn look(child: HWND, data: LPARAM) -> BOOL {
        let state = &mut *(data.0 as *mut Inside);
        let p = raw_pid(child);
        if p != state.outer && class(child) == "Windows.UI.Core.CoreWindow" {
            state.found = p;
            return false.into();
        }
        true.into()
    }
    let mut state = Inside { outer, found: 0 };
    let _ = EnumChildWindows(Some(w), Some(look), LPARAM(&mut state as *mut Inside as isize));
    if state.found != 0 { state.found } else { outer }
}
/// The name a program gives itself, as Task Manager shows it.
unsafe fn description(path: &str) -> Option<String> {
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let size = GetFileVersionInfoSizeW(PCWSTR(wide.as_ptr()), None);
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    GetFileVersionInfoW(PCWSTR(wide.as_ptr()), None, size, data.as_mut_ptr().cast()).ok()?;
    let query = |key: &str| -> Option<(*const u16, u32)> {
        let key: Vec<u16> = key.encode_utf16().chain([0]).collect();
        let (mut at, mut len) = (std::ptr::null_mut(), 0u32);
        VerQueryValueW(data.as_ptr().cast(), PCWSTR(key.as_ptr()), &mut at, &mut len).as_bool().then_some((at as *const u16, len)).filter(|(at, len)| !at.is_null() && *len > 0)
    };
    let (languages, bytes) = query("\\VarFileInfo\\Translation")?;
    if bytes < 4 {
        return None;
    }
    let (language, page) = (*languages, *languages.add(1));
    let (text, len) = query(&format!("\\StringFileInfo\\{language:04x}{page:04x}\\FileDescription"))?;
    let text = String::from_utf16_lossy(std::slice::from_raw_parts(text, len as usize));
    let text = text.trim_matches(['\0', ' ']).to_owned();
    (!text.is_empty() && text.chars().count() <= 48).then_some(text)
}
pub(super) unsafe fn app_name(process: u32) -> String {
    static NAMES: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
    let path = program(process);
    if path.is_empty() {
        return "Application".into();
    }
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    names
        .entry(path)
        .or_insert_with_key(|path| {
            let stem = stem(path);
            let known = KNOWN.iter().find(|(exe, ..)| *exe == stem).map(|(_, name, _)| (*name).to_owned());
            known.or_else(|| unsafe { description(path) }).unwrap_or(stem)
        })
        .clone()
}
/// The visible frame of a window. `GetWindowRect` includes an invisible
/// resize border, which puts a maximized window a few pixels off its display.
pub(super) unsafe fn frame_rect(w: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut r as *mut RECT).cast(), size_of::<RECT>() as u32).is_ok()
        && r.right > r.left
        && r.bottom > r.top
    {
        return Some(r);
    }
    GetWindowRect(w, &mut r).is_ok().then_some(r)
}
/// Cloaked windows (other virtual desktops, suspended store apps) are listed
/// as visible but draw nothing.
pub(super) unsafe fn cloaked(w: HWND) -> bool {
    cloak(w) != 0
}
unsafe fn cloak(w: HWND) -> u32 {
    let mut state = 0u32;
    let read = DwmGetWindowAttribute(w, DWMWA_CLOAKED, (&mut state as *mut u32).cast(), size_of::<u32>() as u32);
    if read.is_ok() { state } else { 0 }
}
/// A window a person would call one: not the taskbar, not a menu, not ours.
pub(super) unsafe fn belongs_to_an_app(w: HWND) -> bool {
    if !IsWindowVisible(w).as_bool() || raw_pid(w) == GetCurrentProcessId() {
        return false;
    }
    let ex = WINDOW_EX_STYLE(GetWindowLongW(w, GWL_EXSTYLE) as u32);
    let style = WINDOW_STYLE(GetWindowLongW(w, GWL_STYLE) as u32);
    let shown = ex.contains(WS_EX_APPWINDOW) || !(ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE));
    shown && (GetWindowTextLengthW(w) > 0 || style.contains(WS_CAPTION)) && !SHELL.contains(&class(w).as_str())
}
unsafe fn info(w: HWND) -> Option<WindowInfo> {
    let r = frame_rect(w).filter(|r| r.right - r.left > 96 && r.bottom - r.top > 60)?;
    let pid = pid(w);
    Some(WindowInfo { id: w.0 as usize as u64, pid, title: title(w), app: app_name(pid), bounds: rect(r) })
}
pub(super) unsafe fn every() -> Vec<HWND> {
    unsafe extern "system" fn keep(w: HWND, data: LPARAM) -> BOOL {
        (*(data.0 as *mut Vec<HWND>)).push(w);
        true.into()
    }
    let mut found: Vec<HWND> = Vec::with_capacity(256);
    let _ = EnumWindows(Some(keep), LPARAM(&mut found as *mut Vec<HWND> as isize));
    found
}
/// The window in use, without our own bar: with the bar in front it is the one below.
pub(super) unsafe fn foreground() -> Result<WindowInfo> {
    let front = GetAncestor(GetForegroundWindow(), GA_ROOT);
    if !front.is_invalid() && belongs_to_an_app(front) && !IsIconic(front).as_bool() && !cloaked(front) {
        if let Some(found) = info(front) {
            return Ok(found);
        }
    }
    every()
        .into_iter()
        .filter(|w| belongs_to_an_app(*w) && !IsIconic(*w).as_bool() && !cloaked(*w))
        .find_map(|w| info(w))
        .context("Focus a desktop window first")
}
/// Every window on every display, from the one in front. A private browser window is called "Incognito".
pub fn all_windows() -> Vec<WindowInfo> {
    unsafe {
        let front = GetAncestor(GetForegroundWindow(), GA_ROOT).0 as usize as u64;
        let mut found: Vec<WindowInfo> = every()
            .into_iter()
            .filter(|w| belongs_to_an_app(*w) && !IsIconic(*w).as_bool() && !cloaked(*w))
            .filter_map(|w| info(w))
            .map(|mut w| {
                if see::is_private(&w) {
                    w.title = "Incognito".into();
                }
                w
            })
            .collect();
        // A window kept on top of the others is not the one in use.
        if let Some(at) = found.iter().position(|w| w.id == front) {
            let w = found.remove(at);
            found.insert(0, w);
        }
        found
    }
}
/// The windows that fill the screen on another virtual desktop.
pub fn full_screen_elsewhere() -> Vec<WindowInfo> {
    const BY_THE_SHELL: u32 = 2;
    unsafe {
        every()
            .into_iter()
            .filter(|w| cloak(*w) == BY_THE_SHELL && belongs_to_an_app(*w) && !IsIconic(*w).as_bool())
            .filter_map(|w| info(w))
            .filter(|w| see::screen_of(w.bounds).is_some_and(|(_, s, _)| w.bounds.w >= s.w - 2. && w.bounds.h >= s.h - 2.))
            .map(|mut w| {
                if see::is_private(&w) {
                    w.title = "Incognito".into();
                }
                w
            })
            .collect()
    }
}
/// Presses the X of one window, which asks by itself about anything unsaved.
pub fn close_window(w: &WindowInfo) -> bool {
    unsafe { IsWindow(Some(hwnd(w))).as_bool() && pid(hwnd(w)) == w.pid && PostMessageW(Some(hwnd(w)), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() }
}
/// Windows lets only the program that had the last input change the window in front.
pub(super) unsafe fn bring(w: HWND) -> bool {
    if IsIconic(w).as_bool() {
        let _ = ShowWindow(w, SW_RESTORE);
    }
    for _ in 0..4 {
        if GetForegroundWindow() == w {
            return true;
        }
        // An empty movement of the mouse is an input, and it moves nothing.
        let nothing = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwExtraInfo: TAG, ..Default::default() } } };
        let _ = SendInput(&[nothing], size_of::<INPUT>() as i32);
        let _ = SetForegroundWindow(w);
        thread::sleep(Duration::from_millis(30));
    }
    GetForegroundWindow() == w
}
/// Brings one window in front of everything.
pub fn raise_window(w: &WindowInfo) -> bool {
    unsafe {
        let at = hwnd(w);
        if !IsWindow(Some(at)).as_bool() || pid(at) != w.pid {
            return false;
        }
        // A question of the app answers in place of the window behind it.
        let asks = GetLastActivePopup(at);
        let at = if asks != at && belongs_to_an_app(asks) { asks } else { at };
        bring(at)
    }
}
/// Gives the keyboard back to the window in front when our own bar was the last thing used. It never
/// takes it from an app the user went to.
pub fn give_focus(w: &WindowInfo) -> bool {
    unsafe {
        let front = GetForegroundWindow();
        if front == hwnd(w) {
            return true;
        }
        let ours = front.is_invalid() || raw_pid(front) == GetCurrentProcessId();
        ours && foreground().is_ok_and(|now| same_window(&now, w)) && bring(hwnd(w))
    }
}
/// The app reads what it is sent. One that is still opening has a window already and reads nothing.
pub fn responds(w: &WindowInfo) -> bool {
    unsafe { SendMessageTimeoutW(hwnd(w), WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 250, None).0 != 0 }
}
/// That app is the one in use.
pub fn active(process: u32) -> bool {
    unsafe {
        let front = GetForegroundWindow();
        !front.is_invalid() && pid(GetAncestor(front, GA_ROOT)) == process
    }
}
/// Windows is waiting for the user to say whether something may open.
pub fn system_asks() -> bool {
    use ::windows::Win32::System::StationsAndDesktops::*;
    unsafe {
        // The question about the administrator has a desktop of its own, closed to other programs.
        match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) {
            Ok(desktop) => {
                let _ = CloseDesktop(desktop);
            }
            Err(_) => return true,
        }
        every().into_iter().any(|w| IsWindowVisible(w).as_bool() && !cloaked(w) && matches!(stem(&program(raw_pid(w))).as_str(), "smartscreen" | "consent"))
    }
}

fn plain(name: &str) -> String {
    name.trim().trim_end_matches(".exe").to_lowercase()
}
/// The program and the name of an app, whatever a person calls it.
fn known(name: &str) -> Option<(&'static str, &'static str)> {
    let wanted = plain(name);
    KNOWN.iter().find(|(exe, name, others)| *exe == wanted || name.to_lowercase() == wanted || others.contains(&wanted.as_str())).map(|(exe, name, _)| (*exe, *name))
}
/// Runs on a thread of its own, the way the shell wants its callers.
fn with_shell<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    thread::Builder::new()
        .name("shell".into())
        .spawn(move || unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
            let done = work();
            CoUninitialize();
            done
        })?
        .join()
        .map_err(|_| anyhow::anyhow!("The Windows shell stopped"))?
}
/// Everything in the Start menu, the apps of the Store included: the name shown and the one that opens it.
unsafe fn start_menu() -> Result<Vec<(String, String)>> {
    let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
    let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
    let text = |item: &IShellItem, kind| -> Option<String> {
        let raw = item.GetDisplayName(kind).ok()?;
        let text = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        text
    };
    let mut found = Vec::new();
    while found.len() < 2000 {
        let mut next = [None];
        let mut got = 0;
        if items.Next(&mut next, Some(&mut got)).is_err() || got == 0 {
            break;
        }
        let Some(item) = next[0].take() else { break };
        if let (Some(name), Some(id)) = (text(&item, SIGDN_NORMALDISPLAY), text(&item, SIGDN_PARENTRELATIVEPARSING)) {
            found.push((name, id));
        }
    }
    Ok(found)
}
fn listed() -> Vec<(String, String)> {
    static MENU: Mutex<Option<(Instant, Vec<(String, String)>)>> = Mutex::new(None);
    let mut menu = MENU.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, kept)) = menu.as_ref().filter(|(at, kept)| !kept.is_empty() && at.elapsed() < Duration::from_secs(60)) {
        return kept.clone();
    }
    let read = with_shell(|| unsafe { start_menu() }).unwrap_or_default();
    *menu = Some((Instant::now(), read.clone()));
    read
}
/// The entry of the Start menu with that name, or the only one that begins with it.
fn in_start_menu(name: &str) -> Option<(String, String)> {
    let (wanted, menu) = (plain(name), listed());
    if wanted.chars().count() < 2 {
        return None;
    }
    let names: Vec<String> = known(name).map(|(_, name)| plain(name)).into_iter().chain([wanted.clone()])
        .chain(KNOWN.iter().filter(|(_, n, others)| plain(n) == wanted || others.contains(&wanted.as_str())).flat_map(|(_, n, others)| others.iter().map(|o| (*o).to_owned()).chain([plain(n)])))
        .collect();
    if let Some(found) = menu.iter().find(|(n, _)| names.contains(&plain(n))) {
        return Some(found.clone());
    }
    let begins: Vec<_> = menu.iter().filter(|(n, _)| plain(n).strip_prefix(&wanted).is_some_and(|rest| rest.starts_with(' '))).collect();
    match begins[..] {
        [one] => Some(one.clone()),
        // "Blender 4.5" and "Blender 5.0": the newest.
        [..] => begins.iter().filter(|(n, _)| plain(n)[wanted.len()..].trim().chars().all(|c| c.is_ascii_digit() || c == '.')).max_by(|a, b| a.0.cmp(&b.0)).map(|found| (*found).clone()),
    }
}
/// The name of an installed app, when there is one called like this.
pub(crate) fn installed(name: &str) -> Option<String> {
    if let Some((exe, name)) = known(name) {
        if ["mspaint", "notepad", "explorer", "calc", "systemsettings", "taskmgr", "msedge"].contains(&exe) {
            return Some(name.to_owned());
        }
    }
    in_start_menu(name).map(|(found, _)| known(name).map_or(found, |(_, name)| name.to_owned()))
}
pub(super) fn open(app: &str) -> Result<()> {
    ensure!(!app.trim().is_empty() && app.len() < 200 && !app.chars().any(|c| c.is_control() || "\\/:*?\"<>|".contains(c)), "Choose an installed application by name");
    let found = known(app);
    let called = plain(found.map_or(app, |(_, name)| name));
    // Like on a Mac, an app that is already open comes to the front.
    let open = unsafe {
        every()
            .into_iter()
            .filter(|w| belongs_to_an_app(*w) && (IsIconic(*w).as_bool() || !cloaked(*w)))
            .find(|w| plain(&app_name(pid(*w))) == called)
    };
    if let Some(w) = open {
        if unsafe { bring(w) } {
            return Ok(());
        }
    }
    match found {
        Some(("systemsettings", _)) => return launch("ms-settings:", None),
        Some(("windowsterminal", _)) if launch("wt.exe", None).is_ok() => return Ok(()),
        Some((exe, _)) if launch(&format!("{exe}.exe"), None).is_ok() => return Ok(()),
        _ => {}
    }
    if let Some((_, id)) = in_start_menu(app) {
        return launch(&format!("shell:AppsFolder\\{id}"), None);
    }
    launch(&executable(app)?, None).with_context(|| format!("Could not find or open {app}"))
}
pub(super) fn executable(app: &str) -> Result<String> {
    if app.trim().eq_ignore_ascii_case("safari") {
        bail!("Safari is unavailable on Windows. Choose an installed browser.");
    }
    if let Some((exe, _)) = known(app) {
        return Ok(format!("{exe}.exe"));
    }
    let stem = app.strip_suffix(".exe").unwrap_or(app);
    ensure!(
        !stem.contains('.') && !stem.is_empty() && stem.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')),
        "Choose an installed application by name"
    );
    Ok(format!("{stem}.exe"))
}
/// Opens a file, a folder or an address with its own program.
pub(super) fn launch(name: &str, arg: Option<&str>) -> Result<()> {
    use ::windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};
    // Hand URLs to the Windows shell as one Unicode argument. Never put a
    // search query, application name or URL into a command interpreter.
    ensure!(!name.chars().any(char::is_control), "Invalid destination");
    ensure!(arg.is_none_or(|a| !a.contains('"') && !a.chars().any(char::is_control)), "Invalid destination argument");
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (file, params) = (wide(name), arg.map(|a| wide(&format!("\"{a}\""))));
    with_shell(move || {
        let mut what = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: params.as_ref().map_or(PCWSTR::null(), |p| PCWSTR(p.as_ptr())),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        unsafe { ShellExecuteExW(&mut what) }.context("Windows could not open that destination. Check the selected application.")
    })
}
/// Hides every window of an app. False when it has none.
pub(super) fn hide(app: &str) -> bool {
    let called = plain(known(app).map_or(app, |(_, name)| name));
    let mut any = false;
    unsafe {
        for w in every() {
            if belongs_to_an_app(w) && !IsIconic(w).as_bool() && !cloaked(w) && plain(&app_name(pid(w))) == called {
                any |= ShowWindowAsync(w, SW_MINIMIZE).as_bool();
            }
        }
    }
    any
}
/// Moves a file to the Recycle Bin, where it can be taken back.
pub fn trash(file: &std::path::Path) -> bool {
    use ::windows::Win32::UI::Shell::{IFileOperation, FileOperation, SHCreateItemFromParsingName, FILEOPERATION_FLAGS, FOFX_RECYCLEONDELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING};
    use std::os::windows::ffi::OsStrExt;
    let path: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    let bin = with_shell(move || {
        unsafe {
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None)?;
            let work: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            // Where there is no bin Windows asks before it deletes for good.
            work.SetOperationFlags(FILEOPERATION_FLAGS(FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_NOERRORUI.0 | FOF_SILENT.0 | FOF_WANTNUKEWARNING.0 | FOFX_RECYCLEONDELETE.0))?;
            work.DeleteItem(&item, None)?;
            work.PerformOperations()?;
            Ok(!work.GetAnyOperationsAborted()?.as_bool())
        }
    });
    bin.unwrap_or(false) && !file.exists()
}
