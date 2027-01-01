use super::*;
use crate::guard::{incognito_shield_enabled, private_frame, private_window};
use ::windows::{
    core::{Interface, BSTR, PCWSTR, PWSTR},
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::{
        Foundation::{CloseHandle, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
        Graphics::Gdi::{HMONITOR, MonitorFromPoint, MonitorFromWindow, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL},
        System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
use anyhow::{bail, Context};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{codecs::jpeg::JpegEncoder, RgbImage};
use std::{
    mem::size_of,
    sync::{
        atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU64, Ordering},
        LazyLock, Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

pub(crate) mod apps;
mod field;
mod see;
pub use apps::{active, all_windows, close_window, full_screen_elsewhere, give_focus, raise_window, responds, system_asks, trash};
pub use field::{end_loans, focused_holds, in_field, lend_clipboard, paste, Loan};
pub use see::{at, pointer, snapshot, uncovered};
use apps::{executable, foreground, launch};
use see::{jpeg, ocr, picture, scan};

static LOCK: OnceLock<Arc<Interlock>> = OnceLock::new();
static RUNNING: AtomicBool = AtomicBool::new(false);
static ESC_HELD: AtomicBool = AtomicBool::new(false);
/// What we send carries this mark, so that it is never taken for the user's hand.
pub const TAG: usize = 0x52444658;
static SCAN: Mutex<()> = Mutex::new(());

pub(crate) fn region() -> String {
    ::windows::Globalization::GeographicRegion::new()
        .and_then(|r| r.CodeTwoLetter())
        .map(|code| code.to_string_lossy())
        .unwrap_or_default()
}
#[derive(Default)]
pub struct Native;
fn hwnd(w: &WindowInfo) -> HWND {
    HWND(w.id as usize as *mut _)
}
fn rect(r: RECT) -> Rect {
    Rect {
        x: r.left as f64,
        y: r.top as f64,
        w: (r.right - r.left) as f64,
        h: (r.bottom - r.top) as f64,
    }
}
unsafe fn click_through(w: HWND) -> bool {
    let style = GetWindowLongW(w, GWL_EXSTYLE) as u32;
    style & WS_EX_TRANSPARENT.0 != 0 && style & WS_EX_LAYERED.0 != 0
}
struct Apartment {
    owned: bool,
}
impl Apartment {
    unsafe fn open() -> Result<Self> {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        if hr.is_ok() {
            Ok(Self { owned: true })
        } else if hr == ::windows::Win32::Foundation::RPC_E_CHANGED_MODE {
            Ok(Self { owned: false })
        } else {
            Err(anyhow::anyhow!(hr.message()))
        }
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.owned {
            unsafe { CoUninitialize() }
        }
    }
}

/// The last replies written for the user. Only these may be replaced by a new one.
static OURS: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn writes(reply: &str) {
    let mut ours = OURS.lock().unwrap_or_else(|e| e.into_inner());
    ours.retain(|t| t != reply);
    ours.push(reply.to_owned());
    if ours.len() > 8 {
        ours.remove(0);
    }
}
fn ours() -> Vec<String> {
    OURS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

// ---- The user's hands: any touch pauses a task, Escape twice stops it ----

static START: LazyLock<Instant> = LazyLock::new(Instant::now);
fn now_ms() -> u64 {
    START.elapsed().as_millis() as u64 + 1
}
static TOUCHED: AtomicU64 = AtomicU64::new(0);
/// Whoever has just pressed "yes" in the bar still has a hand on the mouse, and moves it away.
static QUIET_UNTIL: AtomicU64 = AtomicU64::new(0);
/// The mouse may move for this long without pausing the task. Clicks and keys still do.
pub fn expect_moves(seconds: f64) {
    QUIET_UNTIL.store(now_ms() + (seconds * 1000.) as u64, Ordering::SeqCst);
}
/// Seconds since a hand last touched the mouse or the keyboard.
pub fn hands_off() -> f64 {
    let touched = TOUCHED.load(Ordering::SeqCst);
    if RUNNING.load(Ordering::Acquire) && touched > 0 {
        return now_ms().saturating_sub(touched) as f64 / 1000.;
    }
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        if !GetLastInputInfo(&mut last).as_bool() {
            return 0.;
        }
        ::windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(last.dwTime) as f64 / 1000.
    }
}
unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let e = &*(l.0 as *const KBDLLHOOKSTRUCT);
        if e.dwExtraInfo != TAG {
            TOUCHED.store(now_ms(), Ordering::SeqCst);
            let esc = e.vkCode == VK_ESCAPE.0 as u32;
            if matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
                if !esc || !ESC_HELD.swap(true, Ordering::SeqCst) {
                    if let Some(k) = LOCK.get() {
                        k.event(esc);
                    }
                }
            } else if esc {
                ESC_HELD.store(false, Ordering::SeqCst);
            }
        }
    }
    CallNextHookEx(None, code, w, l)
}
/// A hand resting on the mouse moves it by a few points. Who takes it over moves it for real.
#[derive(Default)]
struct Path {
    at: Option<(i32, i32)>,
    last: u64,
    long: i64,
}
impl Path {
    fn moved(&mut self, to: (i32, i32), now: u64, quiet: bool) -> bool {
        let from = self.at.replace(to).unwrap_or(to);
        if now.saturating_sub(self.last) > 400 || quiet {
            self.long = 0;
        }
        self.last = now;
        self.long += i64::from(to.0 - from.0).abs() + i64::from(to.1 - from.1).abs();
        self.long >= 160
    }
}
static PATH: Mutex<Path> = Mutex::new(Path { at: None, last: 0, long: 0 });
unsafe extern "system" fn on_pointer(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let e = &*(l.0 as *const MSLLHOOKSTRUCT);
        let mut path = PATH.lock().unwrap_or_else(|e| e.into_inner());
        if e.dwExtraInfo == TAG {
            // The hand starts again from where we left the pointer.
            path.at = Some((e.pt.x, e.pt.y));
        } else {
            let now = now_ms();
            TOUCHED.store(now, Ordering::SeqCst);
            let counts = match w.0 as u32 {
                WM_MOUSEMOVE => path.moved((e.pt.x, e.pt.y), now, now < QUIET_UNTIL.load(Ordering::SeqCst)),
                WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP => false,
                _ => true,
            };
            drop(path);
            if let Some(k) = LOCK.get().filter(|_| counts) {
                k.event(false);
            }
        }
    }
    CallNextHookEx(None, code, w, l)
}
unsafe fn hooks() -> Result<[HHOOK; 2]> {
    let module = Some(HINSTANCE(GetModuleHandleW(None)?.0));
    let keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0)?;
    match SetWindowsHookExW(WH_MOUSE_LL, Some(on_pointer), module, 0) {
        Ok(pointer) => Ok([keys, pointer]),
        Err(err) => {
            let _ = UnhookWindowsHookEx(keys);
            Err(err.into())
        }
    }
}
unsafe fn listen() -> Result<()> {
    let mut held = hooks()?;
    RUNNING.store(true, Ordering::Release);
    // Windows takes a hook away without a word when the computer was too busy to answer in time.
    let timer = SetTimer(None, 0, 20_000, None);
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).0 > 0 {
        if m.message == WM_TIMER && m.hwnd.is_invalid() {
            if let Ok(fresh) = hooks() {
                for old in std::mem::replace(&mut held, fresh) {
                    let _ = UnhookWindowsHookEx(old);
                }
            }
            continue;
        }
        let _ = TranslateMessage(&m);
        DispatchMessageW(&m);
    }
    let _ = KillTimer(None, timer);
    RUNNING.store(false, Ordering::Release);
    if let Some(l) = LOCK.get() {
        l.stop()
    }
    for old in held {
        let _ = UnhookWindowsHookEx(old);
    }
    Ok(())
}

// ---- Our own windows, which a click of ours goes through ----

static WIDGET: AtomicIsize = AtomicIsize::new(0);
static OVERLAY: AtomicIsize = AtomicIsize::new(0);
static LETTING: AtomicBool = AtomicBool::new(false);
static LET: AtomicI32 = AtomicI32::new(0);
/// The bar that takes the mouse.
pub fn track_widget(window: isize) {
    WIDGET.store(window, Ordering::SeqCst);
}
/// The sheet over the whole screen, which never takes it.
pub fn track_overlay(window: isize) {
    OVERLAY.store(window, Ordering::SeqCst);
}
/// -1 while a click is going through, otherwise how many have. Whoever decides which windows take the
/// mouse looks here: after each one they all take it again.
pub fn letting() -> i32 {
    if LETTING.load(Ordering::SeqCst) { -1 } else { LET.load(Ordering::SeqCst) }
}
/// Lets one click pass through our own floating bar, and gives it back right after.
struct LetThrough(Vec<(HWND, i32)>);
impl LetThrough {
    unsafe fn open() -> Self {
        LETTING.store(true, Ordering::SeqCst);
        let mut opened = Vec::new();
        for at in [WIDGET.load(Ordering::SeqCst), OVERLAY.load(Ordering::SeqCst)] {
            let w = HWND(at as *mut _);
            if at != 0 && IsWindow(Some(w)).as_bool() && IsWindowVisible(w).as_bool() && !click_through(w) {
                let style = GetWindowLongW(w, GWL_EXSTYLE);
                SetWindowLongW(w, GWL_EXSTYLE, style | (WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0) as i32);
                opened.push((w, style));
            }
        }
        thread::sleep(Duration::from_millis(45));
        Self(opened)
    }
}
impl Drop for LetThrough {
    fn drop(&mut self) {
        thread::sleep(Duration::from_millis(90));
        for (w, style) in &self.0 {
            unsafe { SetWindowLongW(*w, GWL_EXSTYLE, *style) };
        }
        LET.fetch_add(1, Ordering::SeqCst);
        LETTING.store(false, Ordering::SeqCst);
    }
}
/// What a click at this point would reach: 0 that window, 2 another app is in use, 3 our own bar, 4 another
/// window of the same app, 5 another app, 6 nothing.
/// Where a window that goes past the free part of its screen fits in it, no smaller than needed.
fn inside(window: Rect, free: Rect) -> Rect {
    let (w, h) = (window.w.min(free.w), window.h.min(free.h));
    Rect { x: window.x.clamp(free.x, free.x + free.w - w), y: window.y.clamp(free.y, free.y + free.h - h), w, h }
}
/// Puts a window at a place, without counting the border to drag that nobody sees.
unsafe fn place(w: HWND, wanted: Rect) -> Result<()> {
    let mut outer = RECT::default();
    GetWindowRect(w, &mut outer)?;
    let (outer, inner) = (rect(outer), rect(apps::frame_rect(w).context("Window unavailable")?));
    SetWindowPos(
        w,
        None,
        (wanted.x - (inner.x - outer.x)) as i32,
        (wanted.y - (inner.y - outer.y)) as i32,
        (wanted.w + outer.w - inner.w) as i32,
        (wanted.h + outer.h - inner.h) as i32,
        SWP_NOZORDER | SWP_NOACTIVATE,
    )?;
    Ok(())
}
/// A window that goes past the edge cannot be photographed nor clicked where it is hidden. It happens when the
/// scale of the screen changes, or to who drags it half away. Across two screens it stays where it is.
unsafe fn bring_inside(win: &WindowInfo) -> bool {
    const SLACK: f64 = 14.;
    let (w, b) = (hwnd(win), win.bounds);
    if IsZoomed(w).as_bool() || IsIconic(w).as_bool() || b.w < 60. || b.h < 60. {
        return false;
    }
    let corners = [(b.x + SLACK, b.y + SLACK), (b.x + b.w - SLACK, b.y + SLACK), (b.x + SLACK, b.y + b.h - SLACK), (b.x + b.w - SLACK, b.y + b.h - SLACK)];
    if corners.iter().all(|(x, y)| !MonitorFromPoint(POINT { x: *x as i32, y: *y as i32 }, MONITOR_DEFAULTTONULL).is_invalid()) {
        return false;
    }
    let touches = |m: &HMONITOR| unsafe { see::monitor(*m) }.and_then(|(place, _)| see::overlap(place, b)).is_some_and(|r| r.w > SLACK && r.h > SLACK);
    if see::monitors().iter().filter(|m| touches(m)).count() > 1 {
        return false;
    }
    let Some((_, free)) = see::monitor(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST)) else { return false };
    let moved = place(w, inside(b, free)).is_ok();
    if moved {
        thread::sleep(Duration::from_millis(350));
    }
    moved
}
unsafe fn hit(win: &WindowInfo, x: f64, y: f64) -> i32 {
    if !RUNNING.load(Ordering::Acquire) {
        return 1;
    }
    if !active(win.pid) {
        return 2;
    }
    let point = POINT { x: x.round() as i32, y: y.round() as i32 };
    let over = WindowFromPoint(point);
    // A window can go past the edge of the screen. The mouse cannot: it would click on the edge instead.
    if over.is_invalid() || MonitorFromPoint(point, MONITOR_DEFAULTTONULL).is_invalid() {
        return 6;
    }
    let root = GetAncestor(over, GA_ROOT);
    if root == hwnd(win) || GetAncestor(over, GA_ROOTOWNER) == hwnd(win) && !WINDOW_STYLE(GetWindowLongW(root, GWL_STYLE) as u32).contains(WS_CAPTION) {
        return 0;
    }
    let mut process = 0;
    GetWindowThreadProcessId(root, Some(&mut process));
    if process == GetCurrentProcessId() {
        return 3;
    }
    if apps::pid(root) == win.pid {
        // A list that opens from a control is a small window without a title.
        let bare = !WINDOW_STYLE(GetWindowLongW(root, GWL_STYLE) as u32).contains(WS_CAPTION);
        return if bare && GetWindowTextLengthW(root) == 0 { 0 } else { 4 };
    }
    5
}
fn why(hit: i32) -> &'static str {
    match hit {
        1 => "Input monitor unavailable",
        2 => "Another app took focus",
        3 => "Move the floating controls away from the target",
        4 => "Another window of this app is in front",
        5 => "A different app is covering this control",
        _ => "No visible window at the target",
    }
}

// ---- Keys and mouse ----

fn send(inputs: &[INPUT]) -> Result<()> {
    ensure!(
        unsafe { SendInput(inputs, size_of::<INPUT>() as i32) } == inputs.len() as u32,
        "Input blocked by desktop privileges"
    );
    Ok(())
}
fn key(code: VIRTUAL_KEY, unicode: u16, up: bool) -> INPUT {
    let mut flag = KEYBD_EVENT_FLAGS(0);
    if up {
        flag |= KEYEVENTF_KEYUP
    }
    let scan = if unicode != 0 {
        flag |= KEYEVENTF_UNICODE;
        unicode
    } else {
        // The keys between the letters and the numbers, which some apps tell apart from those of the numbers.
        if matches!(code, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_INSERT | VK_DELETE | VK_DIVIDE | VK_MEDIA_PLAY_PAUSE | VK_MEDIA_NEXT_TRACK | VK_MEDIA_PREV_TRACK) {
            flag |= KEYEVENTF_EXTENDEDKEY;
        }
        unsafe { MapVirtualKeyW(code.0 as u32, MAPVK_VK_TO_VSC) as u16 }
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: code, wScan: scan, dwFlags: flag, time: 0, dwExtraInfo: TAG },
        },
    }
}
/// A key with its modifiers pressed for real. Whatever happens, none of them stays down.
fn chord(held: &[VIRTUAL_KEY], code: VIRTUAL_KEY) -> Result<()> {
    let pause = || thread::sleep(Duration::from_millis(9));
    let mut done = Ok(());
    for m in held {
        done = done.and(send(&[key(*m, 0, false)]));
    }
    if !held.is_empty() {
        pause();
    }
    done = done.and_then(|()| send(&[key(code, 0, false)]));
    pause();
    let up = send(&[key(code, 0, true)]);
    for m in held.iter().rev() {
        let _ = send(&[key(*m, 0, true)]);
    }
    done.and(up)
}
/// How one character reaches the app in front.
enum Stroke {
    /// A key of its keyboard, like a person would.
    Key([INPUT; 2], bool),
    /// A character its keyboard does not have. Two of these in the queue of a busy app can both come out as
    /// the last one: the new Notepad of Windows 11 does it. They need time around them.
    Apart(Vec<INPUT>),
}
/// The keyboard of the app in front, which can speak another language than ours.
struct Keyboard {
    layout: HKL,
    capitals: bool,
}
impl Keyboard {
    fn in_front() -> Self {
        Self {
            layout: unsafe { GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None)) },
            // Only a thread that has read no key yet sees Caps Lock as it is now.
            capitals: thread::spawn(|| unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 == 1).join().unwrap_or(false),
        }
    }
    fn stroke(&self, c: char) -> Stroke {
        let mut units = [0u16; 2];
        let units: &[u16] = c.encode_utf16(&mut units);
        let found = if units.len() == 1 && !c.is_control() { self.find(units[0]) } else { None };
        if let Some((code, shift)) = found {
            let scan = unsafe { MapVirtualKeyExW(code as u32, MAPVK_VK_TO_VSC, Some(self.layout)) } as u16;
            let press = |up: bool| {
                let mut input = key(VIRTUAL_KEY(code), 0, up);
                input.Anonymous.ki.wScan = scan;
                input
            };
            return Stroke::Key([press(false), press(true)], shift);
        }
        Stroke::Apart(units.iter().flat_map(|unit| [key(VIRTUAL_KEY(0), *unit, false), key(VIRTUAL_KEY(0), *unit, true)]).collect())
    }
    /// The key that writes this character, and whether it takes Shift. Not one that waits for the next key,
    /// like an accent, nor one that needs AltGr.
    fn find(&self, unit: u16) -> Option<(u16, bool)> {
        let found = unsafe { VkKeyScanExW(unit, self.layout) };
        let (code, state) = (found as u16 & 0xff, found as u16 >> 8);
        if found == -1 || state > 1 {
            return None;
        }
        let writes = |shift: bool| unsafe {
            let (mut down, mut out) = ([0u8; 256], [0u16; 4]);
            down[VK_SHIFT.0 as usize] = if shift { 0x80 } else { 0 };
            down[VK_CAPITAL.0 as usize] = u8::from(self.capitals);
            let scan = MapVirtualKeyExW(code as u32, MAPVK_VK_TO_VSC, Some(self.layout));
            // 4: only asks, without touching the accent the user may have just pressed.
            ToUnicodeEx(code as u32, scan, &down, &mut out, 4, Some(self.layout)) == 1 && out[0] == unit
        };
        [state == 1, state != 1].into_iter().find(|shift| writes(*shift)).map(|shift| (code, shift))
    }
}
/// Shift held for real. Whatever happens, it comes up again.
struct Shift;
impl Shift {
    fn hold() -> Result<Self> {
        send(&[key(VK_SHIFT, 0, false)])?;
        thread::sleep(Duration::from_millis(9));
        Ok(Self)
    }
}
impl Drop for Shift {
    fn drop(&mut self) {
        thread::sleep(Duration::from_millis(9));
        let _ = send(&[key(VK_SHIFT, 0, true)]);
    }
}
/// Writes in the field with the cursor. `before` runs ahead of every few characters and can stop it.
fn write(text: &str, before: &mut dyn FnMut(usize) -> Result<()>) -> Result<()> {
    let keyboard = Keyboard::in_front();
    // The letters in a row that go the same way: with or without Shift, or one by one.
    let mut rows: Vec<(Option<bool>, Vec<Vec<INPUT>>)> = Vec::new();
    for c in text.chars() {
        let (way, press) = match keyboard.stroke(c) {
            Stroke::Key(press, shift) => (Some(shift), press.to_vec()),
            Stroke::Apart(press) => (None, press),
        };
        match rows.last_mut() {
            Some((last, row)) if *last == way => row.push(press),
            _ => rows.push((way, vec![press])),
        }
    }
    let mut sent = 0;
    for (way, row) in rows {
        let _shift = (way == Some(true)).then(Shift::hold).transpose()?;
        let (together, after) = if way.is_some() { (16, 4) } else { (1, 40) };
        if way.is_none() {
            thread::sleep(Duration::from_millis(after));
        }
        for some in row.chunks(together) {
            before(sent)?;
            send(&some.concat())?;
            sent += 1;
            thread::sleep(Duration::from_millis(after));
        }
    }
    Ok(())
}
/// How many characters of this text the keyboard in front does not have.
fn apart(text: &str) -> usize {
    let keyboard = Keyboard::in_front();
    text.chars().filter(|c| matches!(keyboard.stroke(*c), Stroke::Apart(_))).count()
}
fn mouse(flags: MOUSE_EVENT_FLAGS, x: f64, y: f64, data: i32) -> INPUT {
    let (ox, oy, w, h) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    // The middle of the pixel, or Windows rounds it to the one before.
    let value = |v: f64, o: i32, n: i32| (((v.round() - o as f64) + 0.5) * 65536. / n.max(1) as f64) as i32;
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: value(x, ox, w),
                dy: value(y, oy, h),
                mouseData: data as u32,
                dwFlags: flags | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                time: 0,
                dwExtraInfo: TAG,
            },
        },
    }
}
fn move_to(x: f64, y: f64) -> Result<()> {
    send(&[mouse(MOUSEEVENTF_MOVE, x, y, 0)])
}
/// The button that clicks, pressed and let go. Who uses the mouse with the left hand swaps the two, and
/// Windows does it after the event is sent.
fn main_button() -> (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS) {
    if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP) } else { (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP) }
}
fn button(down: bool, x: f64, y: f64) -> Result<()> {
    let (press, release) = main_button();
    send(&[mouse(MOUSEEVENTF_MOVE | if down { press } else { release }, x, y, 0)])
}
/// An app that has just been opened shows its window a moment before it is the active one.
fn settle(w: &WindowInfo) {
    let since = Instant::now();
    while since.elapsed() < Duration::from_millis(900) && !active(w.pid) {
        thread::sleep(Duration::from_millis(45));
    }
}
fn reach(w: &WindowInfo, points: &[(f64, f64)]) -> Result<Option<LetThrough>> {
    settle(w);
    let mut through = None;
    for (x, y) in points {
        let mut found = unsafe { hit(w, *x, *y) };
        if found == 3 && through.is_none() {
            through = Some(unsafe { LetThrough::open() });
            found = unsafe { hit(w, *x, *y) };
        }
        if found != 0 {
            eprintln!("Punto coperto ({found}) a {x:.0},{y:.0} nella finestra {} di {}", w.id, w.app);
            bail!("{}", why(found));
        }
    }
    Ok(through)
}
/// Draws by hand: each stroke is a line through its points, with the button held down.
pub fn draw(w: &WindowInfo, strokes: &[Vec<(f64, f64)>], live: &dyn Fn() -> bool) -> Result<()> {
    let ends: Vec<(f64, f64)> = strokes.iter().filter_map(|s| s.first().copied()).collect();
    let _through = reach(w, &ends)?;
    for stroke in strokes {
        let Some((&start, rest)) = stroke.split_first() else { continue };
        ensure!(live(), "Input stopped");
        move_to(start.0, start.1)?;
        thread::sleep(Duration::from_millis(12));
        button(true, start.0, start.1)?;
        let (mut last, mut going) = (start, true);
        // Some apps start the line only once the button has been down for a moment.
        thread::sleep(Duration::from_millis(16));
        for &(x, y) in rest {
            let steps = ((x - last.0).hypot(y - last.1) / 9.0).ceil().max(1.0) as usize;
            let from = last;
            for i in 1..=steps {
                going = live();
                if !going {
                    break;
                }
                let f = i as f64 / steps as f64;
                last = (from.0 + (x - from.0) * f, from.1 + (y - from.1) * f);
                let _ = move_to(last.0, last.1);
                thread::sleep(Duration::from_millis(4));
            }
            if !going {
                break;
            }
            // A corner needs a point of its own, or the app cuts it.
            thread::sleep(Duration::from_millis(8));
        }
        button(false, last.0, last.1)?;
        ensure!(going, "Input stopped");
        thread::sleep(Duration::from_millis(24));
    }
    Ok(())
}
/// Rests the mouse on a point, for the apps that send their keys to whatever is under it.
pub fn hover(w: &WindowInfo, (x, y): (f64, f64)) -> Result<()> {
    let _through = reach(w, &[(x, y)])?;
    move_to(x - 3., y)?;
    move_to(x, y)?;
    thread::sleep(Duration::from_millis(60));
    Ok(())
}
/// One click on a point that has no name.
pub fn click_at(w: &WindowInfo, (x, y): (f64, f64)) -> Result<()> {
    let _through = reach(w, &[(x, y)])?;
    move_to(x, y)?;
    thread::sleep(Duration::from_millis(30));
    button(true, x, y)?;
    thread::sleep(Duration::from_millis(20));
    button(false, x, y)
}
/// The keys are named with the numbers of a Mac keyboard, which the rest of the code speaks.
fn virtual_key(mac: i32) -> Option<VIRTUAL_KEY> {
    const LETTERS: &[(i32, u8)] = &[
        (0, b'A'), (1, b'S'), (2, b'D'), (3, b'F'), (4, b'H'), (5, b'G'), (6, b'Z'), (7, b'X'), (8, b'C'), (9, b'V'), (11, b'B'),
        (12, b'Q'), (13, b'W'), (14, b'E'), (15, b'R'), (16, b'Y'), (17, b'T'), (31, b'O'), (32, b'U'), (34, b'I'), (35, b'P'),
        (37, b'L'), (38, b'J'), (40, b'K'), (45, b'N'), (46, b'M'), (18, b'1'), (19, b'2'), (20, b'3'), (21, b'4'), (23, b'5'),
        (22, b'6'), (26, b'7'), (28, b'8'), (25, b'9'), (29, b'0'),
    ];
    if let Some((_, c)) = LETTERS.iter().find(|(code, _)| *code == mac) {
        return Some(VIRTUAL_KEY(*c as u16));
    }
    Some(match mac {
        24 => VK_OEM_PLUS, 27 => VK_OEM_MINUS, 43 => VK_OEM_COMMA, 47 => VK_OEM_PERIOD, 44 => VK_OEM_2, 41 => VK_OEM_1,
        39 => VK_OEM_7, 33 => VK_OEM_4, 30 => VK_OEM_6, 42 => VK_OEM_5, 50 => VK_OEM_3,
        36 | 76 => VK_RETURN, 48 => VK_TAB, 49 => VK_SPACE, 51 => VK_BACK, 53 => VK_ESCAPE, 117 => VK_DELETE,
        65 => VK_DECIMAL, 67 => VK_MULTIPLY, 69 => VK_ADD, 75 => VK_DIVIDE, 78 => VK_SUBTRACT,
        82..=89 => VIRTUAL_KEY(VK_NUMPAD0.0 + (mac - 82) as u16), 91 => VK_NUMPAD8, 92 => VK_NUMPAD9,
        122 => VK_F1, 120 => VK_F2, 99 => VK_F3, 118 => VK_F4, 96 => VK_F5, 97 => VK_F6, 98 => VK_F7, 100 => VK_F8,
        101 => VK_F9, 109 => VK_F10, 103 => VK_F11, 111 => VK_F12,
        115 => VK_HOME, 119 => VK_END, 116 => VK_PRIOR, 121 => VK_NEXT, 123 => VK_LEFT, 124 => VK_RIGHT, 125 => VK_DOWN, 126 => VK_UP,
        _ => return None,
    })
}
/// Command and Control are both Ctrl here.
fn modifiers(flags: u64) -> Vec<VIRTUAL_KEY> {
    [(0x14_0000, VK_CONTROL), (0x8_0000, VK_MENU), (0x2_0000, VK_SHIFT)].into_iter().filter(|(bits, _)| flags & bits != 0).map(|(_, key)| key).collect()
}
pub fn press(w: &WindowInfo, keys: &[Press], live: &dyn Fn() -> bool) -> Result<()> {
    settle(w);
    for press in keys {
        ensure!(live(), "Input stopped");
        ensure!(active(w.pid), "Another app took focus");
        match press {
            Press::Key { code, flags } => chord(&modifiers(*flags), virtual_key(*code).context("Unknown key")?)?,
            Press::Text(text) => {
                // Apps without fields read one key at a time.
                let keyboard = Keyboard::in_front();
                for c in text.chars() {
                    match keyboard.stroke(c) {
                        Stroke::Key([down, _], shift) => chord(if shift { &[VK_SHIFT] } else { &[] }, unsafe { down.Anonymous.ki.wVk })?,
                        Stroke::Apart(press) => {
                            send(&press)?;
                            thread::sleep(Duration::from_millis(30));
                        }
                    }
                    thread::sleep(Duration::from_millis(18));
                }
            }
        }
        thread::sleep(Duration::from_millis(140));
    }
    Ok(())
}
fn valid_http_url(url: &str) -> Result<()> {
    let parsed = reqwest::Url::parse(url).context("Invalid URL")?;
    ensure!(
        matches!(parsed.scheme(), "http" | "https")
            && !url.starts_with('-')
            && !url.contains('"')
            && !url.chars().any(|c| c.is_control() || c.is_whitespace()),
        "Use an http or https URL"
    );
    Ok(())
}

// ---- Sound and colors of the system ----

enum Volume {
    Mute(bool),
    To(i32),
    By(i32),
}
fn volume(change: Volume) -> Result<i32> {
    use ::windows::Win32::Media::Audio::{eConsole, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator};
    unsafe {
        let _com = Apartment::open()?;
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let knob: IAudioEndpointVolume = devices.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)?;
        let now = (knob.GetMasterVolumeLevelScalar()? * 100.).round() as i32;
        let to = match change {
            Volume::Mute(on) => {
                knob.SetMute(on, std::ptr::null())?;
                return Ok(now);
            }
            Volume::To(level) => level,
            Volume::By(step) => now + step,
        }
        .clamp(0, 100);
        knob.SetMasterVolumeLevelScalar(to as f32 / 100., std::ptr::null())?;
        if to > 0 {
            knob.SetMute(false, std::ptr::null())?;
        }
        Ok(to)
    }
}
/// None turns it over.
fn dark(on: Option<bool>) -> Result<()> {
    use ::windows::{core::w, Win32::System::Registry::*};
    let path = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    unsafe {
        let (mut light, mut size) = (1u32, 4u32);
        let _ = RegGetValueW(HKEY_CURRENT_USER, path, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some((&mut light as *mut u32).cast()), Some(&mut size));
        let light = u32::from(!on.unwrap_or(light != 0));
        for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            RegSetKeyValueW(HKEY_CURRENT_USER, path, name, REG_DWORD.0, Some((&light as *const u32).cast()), 4).ok()?;
        }
        let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").0 as isize), SMTO_ABORTIFHUNG, 200, None);
    }
    Ok(())
}
impl Native {
    fn read_window_once(&self, pixels: bool) -> Result<Frame> {
        let _guard = SCAN.lock().unwrap_or_else(|e| e.into_inner());
        let mut win = unsafe { foreground()? };
        ensure!(!see::is_private(&win), "Incognito or private window excluded");
        if crate::guard::spoken_policy() && unsafe { bring_inside(&win) } {
            win = unsafe { foreground()? };
        }
        let mut f = unsafe { scan(&win) }.unwrap_or_else(|_| Frame {
            window: win.clone(),
            source: "Screen".into(),
            ..Default::default()
        });
        ensure!(!private_frame(&f), "Incognito or private window excluded");
        let weak = needs_ocr(&f);
        if !f.restricted && (pixels || weak) {
            let start = Instant::now();
            match unsafe { picture(&win) } {
                Ok((bytes, w, h)) => {
                    let encoded = jpeg(&bytes, w, h, 1024, 65)?;
                    if weak {
                        let _ = ocr(&mut f, &bytes, w, h);
                        f.observe_visual(&encoded);
                    }
                    if pixels {
                        f.jpeg = encoded;
                    }
                }
                Err(e) if f.targets.is_empty() => return Err(e),
                Err(_) => f.source.push_str(" (pixels withheld)"),
            }
            f.clocks.capture = elapsed(start);
        }
        ensure!(
            same_window(&unsafe { foreground()? }, &win),
            "Front window changed during capture"
        );
        grid(&mut f);
        annotate(&mut f);
        f.index()?;
        Ok(f)
    }
    fn info(&self, document: impl Fn(&WindowInfo) -> bool) -> Result<LaunchInfo> {
        let win = unsafe { foreground()? };
        // With our own bar in use, the window below it is the one that is meant. The same goes for a bubble of
        // the browser, such as the one that offers to save a password.
        let front = unsafe { GetForegroundWindow() };
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(front, Some(&mut process)) };
        if front != hwnd(&win) && process != win.pid && process != unsafe { GetCurrentProcessId() } {
            return Ok(LaunchInfo::default());
        }
        let read = crate::navigation::is_browser(&win.app) && document(&win);
        let (title, document) = if read && !see::is_private(&win) {
            (win.title.clone(), unsafe { see::document(&win) }.unwrap_or_default())
        } else {
            Default::default()
        };
        Ok(LaunchInfo { app: win.app, pid: win.pid, title, document, window: win.id as u32 })
    }
}
impl DesktopDriver for Native {
    fn permissions(&self) -> Permissions {
        Permissions {
            capture: true,
            accessibility: true,
            monitor: RUNNING.load(Ordering::Acquire),
            monitor_allowed: true,
            microphone: true,
        }
    }
    fn permissions_page(&self, kind: &str) -> Result<()> {
        let uri = match kind {
            "microphone" => "ms-settings:privacy-microphone",
            "capture" => "ms-settings:privacy-graphicscaptureprogrammatic",
            "monitor" | "accessibility" => "ms-settings:easeofaccess-keyboard",
            _ => bail!("Unknown permission"),
        };
        std::process::Command::new("explorer.exe")
            .arg(uri)
            .spawn()?;
        Ok(())
    }
    fn monitor(&self, lock: Arc<Interlock>) -> Result<()> {
        static STARTING: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = STARTING.lock().unwrap();
        if let Some(existing) = LOCK.get() {
            ensure!(Arc::ptr_eq(&lock, existing), "Monitor already attached");
            if self.permissions().monitor {
                return Ok(());
            }
        } else {
            let _ = LOCK.set(lock);
        }
        thread::spawn(|| unsafe {
            let _ = listen();
        });
        for _ in 0..120 {
            if self.permissions().monitor {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(4))
        }
        bail!("Keyboard and mouse hooks unavailable")
    }
    fn observe(&self, pixels: bool) -> Result<Frame> {
        // A page that is loading changes while it is being read. It is read again.
        for wait in [40, 90, 160, 250] {
            match self.read_window_once(pixels) {
                Err(e) if crate::guard::spoken_policy() && e.to_string() == "Front window changed during capture" => thread::sleep(Duration::from_millis(wait)),
                read => return read,
            }
        }
        self.read_window_once(pixels)
    }
    fn displays(&self, list_windows: bool) -> Result<Vec<Display>> {
        Ok(see::displays(list_windows))
    }
    fn focus(&self, w: &WindowInfo) -> Result<()> {
        ensure!(same_window(&unsafe { foreground()? }, w), "Window changed");
        ensure!(unsafe { apps::bring(hwnd(w)) }, "Return to the selected window");
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<()> {
        valid_http_url(url)?;
        launch(url, None)
    }
    fn open_url_in(&self, url: &str, browser: Option<&str>) -> Result<()> {
        valid_http_url(url)?;
        if let Some(browser) = browser {
            launch(&executable(browser)?, Some(url))
        } else {
            self.open_url(url)
        }
    }
    fn launch_info_auto(&self) -> Result<LaunchInfo> {
        self.info(|_| true)
    }
    fn launch_info(&self, expected_browser: Option<u32>) -> Result<LaunchInfo> {
        self.info(|w| expected_browser == Some(w.pid))
    }
    fn open_app(&self, app: &str) -> Result<()> {
        apps::open(app)
    }
    fn hide_app(&self, app: &str) -> Result<bool> {
        Ok(apps::hide(app))
    }
    fn window_action(&self, action: &str, _display: Option<u32>) -> Result<String> {
        let win = unsafe { foreground()? };
        let w = hwnd(&win);
        unsafe {
            if action == "minimize" {
                let _ = ShowWindowAsync(w, SW_MINIMIZE);
                return Ok(format!("Minimized {}.", win.app));
            }
            if action == "maximize" {
                let _ = ShowWindowAsync(w, SW_MAXIMIZE);
                return Ok(format!("Expanded {} to fill the screen.", win.app));
            }
            ensure!(matches!(action, "left" | "right" | "center"), "Unknown window action");
            if IsZoomed(w).as_bool() {
                let _ = ShowWindow(w, SW_RESTORE);
                thread::sleep(Duration::from_millis(120));
            }
            let (_, free) = see::monitor(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST)).context("Display unavailable")?;
            let inner = rect(apps::frame_rect(w).context("Window unavailable")?);
            let wanted = match action {
                "left" => Rect { w: (free.w / 2.).floor(), ..free },
                "right" => Rect { x: free.x + (free.w / 2.).floor(), w: free.w - (free.w / 2.).floor(), ..free },
                _ => {
                    let (w, h) = (inner.w.min(free.w), inner.h.min(free.h));
                    Rect { x: free.x + (free.w - w) / 2., y: free.y + (free.h - h) / 2., w, h }
                }
            };
            place(w, wanted)?;
        }
        Ok(match action {
            "left" => format!("Tiled {} to the left half.", win.app),
            "right" => format!("Tiled {} to the right half.", win.app),
            _ => format!("Centered {}.", win.app),
        })
    }
    fn system_command(&self, raw: &str) -> Result<Option<String>> {
        let clean = raw.trim().trim_matches(|c: char| c.is_ascii_punctuation() || c.is_whitespace()).to_lowercase();
        Ok(Some(match clean.as_str() {
            "mute" | "mute volume" | "mute mac" | "mute audio" => {
                volume(Volume::Mute(true))?;
                "Muted system volume.".into()
            }
            "unmute" | "unmute volume" | "unmute mac" | "unmute audio" => {
                volume(Volume::Mute(false))?;
                "Unmuted system volume.".into()
            }
            "volume up" | "turn volume up" | "louder" | "turn up volume" | "turn up the volume" => format!("Raised volume to {}%.", volume(Volume::By(12))?),
            "volume down" | "turn volume down" | "quieter" | "lower volume" | "turn down volume" | "turn down the volume" => format!("Lowered volume to {}%.", volume(Volume::By(-12))?),
            "dark mode" | "dark mode on" | "enable dark mode" | "turn on dark mode" | "switch to dark mode" => {
                dark(Some(true))?;
                "Enabled dark mode.".into()
            }
            "light mode" | "dark mode off" | "disable dark mode" | "turn off dark mode" | "switch to light mode" => {
                dark(Some(false))?;
                "Switched to light mode.".into()
            }
            "toggle dark mode" | "toggle appearance" => {
                dark(None)?;
                "Toggled dark mode.".into()
            }
            other => {
                let level = ["set volume to ", "set the volume to ", "volume to ", "volume "].iter().find_map(|p| other.strip_prefix(p));
                let Some(level) = level.and_then(|l| l.trim().trim_end_matches('%').trim().parse::<u32>().ok()) else { return Ok(None) };
                format!("Set volume to {}%.", volume(Volume::To(level.min(100) as i32))?)
            }
        }))
    }
    fn text_focused(&self, window: &WindowInfo, at: (f64, f64)) -> bool {
        RUNNING.load(Ordering::Acquire) && field::writes_at(window.pid, at)
    }
    fn dispatch(&self, win: &WindowInfo, action: &Action, lock: &Interlock, t: u64) -> Result<()> {
        let check = || -> Result<()> {
            ensure!(lock.live(t), "Input stopped");
            Ok(())
        };
        check()?;
        match &action.gesture {
            Gesture::OpenUrl { url } => return self.open_url(url),
            Gesture::OpenApp { app } => return self.open_app(app),
            _ => {}
        }
        let (x, y) = action.target.rect.center();
        let mut found = unsafe { hit(win, x, y) };
        let spoken = crate::guard::spoken_policy();
        // Our own bar lies over the page. Nobody asked the page to be somewhere else.
        let _through = (found == 3 && spoken).then(|| unsafe {
            let through = LetThrough::open();
            found = hit(win, x, y);
            through
        });
        // A question of the app can sit half under another of its windows, and only the question answers.
        if found == 4 && spoken && raise_window(win) {
            thread::sleep(Duration::from_millis(180));
            found = unsafe { hit(win, x, y) };
        }
        ensure!(found == 0, "{}", why(found));
        let front = || -> Result<()> {
            check()?;
            ensure!(active(win.pid), "Another app took focus");
            Ok(())
        };
        let click = || -> Result<()> {
            check()?;
            let (press, release) = main_button();
            send(&[mouse(MOUSEEVENTF_MOVE, x, y, 0), mouse(press, x, y, 0), mouse(release, x, y, 0)])
        };
        match &action.gesture {
            Gesture::Click => click()?,
            Gesture::Double => {
                click()?;
                thread::sleep(Duration::from_millis(36));
                click()?;
            }
            Gesture::Enter => chord(&[], VK_RETURN)?,
            Gesture::Scroll { lines } => {
                // A notch of the wheel is a good deal more than a line of a trackpad.
                let notches = ((*lines as f64 * 0.4).round() as i32).clamp(-40, 40);
                let notches = if notches == 0 { lines.signum() } else { notches };
                move_to(x, y)?;
                for _ in 0..notches.abs() {
                    check()?;
                    send(&[mouse(MOUSEEVENTF_WHEEL, x, y, 120 * notches.signum())])?;
                    thread::sleep(Duration::from_millis(6));
                }
            }
            Gesture::Drag { to } => {
                let (a, b) = to.center();
                ensure!(unsafe { hit(win, a, b) } == 0, "Drop zone covered");
                move_to(x, y)?;
                button(true, x, y)?;
                let (mut last, mut error) = ((x, y), None);
                for i in 1..=12 {
                    let f = i as f64 / 12.;
                    let next = (x + (a - x) * f, y + (b - y) * f);
                    if let Err(e) = front().and_then(|()| move_to(next.0, next.1)) {
                        error = Some(e);
                        break;
                    }
                    last = next;
                    thread::sleep(Duration::from_millis(8));
                }
                button(false, last.0, last.1)?;
                if let Some(e) = error {
                    return Err(e);
                }
            }
            Gesture::Shortcut { key: name } => {
                front()?;
                let (held, code): (&[VIRTUAL_KEY], _) = match name.as_str() {
                    "minimize" => {
                        let _ = unsafe { ShowWindowAsync(hwnd(win), SW_MINIMIZE) };
                        return Ok(());
                    }
                    "copy" => (&[VK_CONTROL], VK_C),
                    "paste" => (&[VK_CONTROL], VK_V),
                    "select_all" => (&[VK_CONTROL], VK_A),
                    "save" => (&[VK_CONTROL], VK_S),
                    "undo" => (&[VK_CONTROL], VK_Z),
                    "redo" => (&[VK_CONTROL], VK_Y),
                    "find" => (&[VK_CONTROL], VK_F),
                    "address_bar" => (&[VK_CONTROL], VK_L),
                    "new_tab" => (&[VK_CONTROL], VK_T),
                    "close_tab" => (&[VK_CONTROL], VK_W),
                    "next_tab" => (&[VK_CONTROL], VK_TAB),
                    "previous_tab" => (&[VK_CONTROL, VK_SHIFT], VK_TAB),
                    "reopen_tab" => (&[VK_CONTROL, VK_SHIFT], VK_T),
                    "reload" => (&[VK_CONTROL], VK_R),
                    "zoom_in" => (&[VK_CONTROL], VK_ADD),
                    "zoom_out" => (&[VK_CONTROL], VK_SUBTRACT),
                    "zoom_reset" => (&[VK_CONTROL], VK_0),
                    "top" => (&[VK_CONTROL], VK_HOME),
                    "bottom" => (&[VK_CONTROL], VK_END),
                    "back" => (&[VK_MENU], VK_LEFT),
                    "forward" => (&[VK_MENU], VK_RIGHT),
                    "full_screen" => (&[], VK_F11),
                    "video_full_screen" => (&[], VK_F),
                    "media_play" => (&[], VK_MEDIA_PLAY_PAUSE),
                    "media_next" => (&[], VK_MEDIA_NEXT_TRACK),
                    "media_previous" => (&[], VK_MEDIA_PREV_TRACK),
                    "tab" => (&[], VK_TAB),
                    "escape" => (&[], VK_ESCAPE),
                    "enter" => (&[], VK_RETURN),
                    "backspace" => (&[], VK_BACK),
                    "space" => (&[], VK_SPACE),
                    "up" => (&[], VK_UP),
                    "down" => (&[], VK_DOWN),
                    "left" => (&[], VK_LEFT),
                    "right" => (&[], VK_RIGHT),
                    _ => bail!("Unknown shortcut"),
                };
                chord(held, code)?;
            }
            Gesture::Type { text, submit } => {
                click()?;
                let focused = || {
                    for pause in [0, 12, 28, 55, 110, 160] {
                        thread::sleep(Duration::from_millis(pause));
                        if !lock.live(t) {
                            return false;
                        }
                        if field::writes_at(win.pid, (x, y)) {
                            return true;
                        }
                    }
                    false
                };
                ensure!(focused(), "Typing destination is not a verified text field");
                let same = || unsafe { foreground() }.is_ok_and(|now| same_window(&now, win));
                ensure!(same(), "Typing destination changed");
                // A new search takes the place of the old one.
                let replaces = spoken
                    && if crate::guard::is_reply_box(&action.target) {
                        field::reply_gives_way(win.pid)?
                    } else {
                        crate::guard::is_search_field(&action.target) || field::only_backslashes(win.pid)
                    };
                if replaces {
                    check()?;
                    chord(&[VK_CONTROL], VK_A)?;
                    thread::sleep(Duration::from_millis(25));
                }
                // Many characters that are not on the keyboard, such as another alphabet, go in with one paste. So
                // does everything in a field that reads the keys late.
                let pasted = (field::reads_late(win.pid) || apart(text) > 12) && {
                    front()?;
                    matches!(field::paste(win.pid, text), Pasted::Seen | Pasted::Sent)
                };
                if !pasted {
                    write(text, &mut |i| {
                        front()?;
                        ensure!(i == 0 || i % 4 != 0 || focused(), "Typing destination is not a verified text field");
                        Ok(())
                    })?;
                }
                if *submit {
                    thread::sleep(Duration::from_millis(30));
                    ensure!(same() && focused(), "Typing destination changed before Enter");
                    check()?;
                    chord(&[], VK_RETURN)?;
                }
            }
            Gesture::OpenUrl { .. } | Gesture::OpenApp { .. } => {}
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_window_past_the_edge_fits_in_the_screen() {
        let r = |x, y, w, h| Rect { x, y, w, h };
        let free = r(0., 0., 1920., 1008.);
        assert_eq!(inside(r(-2., 0., 1926., 1395.), free), r(0., 0., 1920., 1008.), "taller than the screen");
        assert_eq!(inside(r(1500., 700., 800., 600.), free), r(1120., 408., 800., 600.), "dragged half away");
        assert_eq!(inside(r(2100., 200., 800., 600.), r(1920., 0., 1280., 984.)), r(2100., 200., 800., 600.), "on the second screen");
    }
    #[test]
    fn a_hand_that_rests_on_the_mouse_does_not_take_over() {
        let mut path = Path::default();
        for i in 0..20 {
            assert!(!path.moved((i % 3, 0), 1000 + i as u64 * 20, false), "a tremor");
        }
        let mut path = Path::default();
        assert!(!path.moved((0, 0), 1000, false) && !path.moved((90, 0), 1020, false));
        assert!(path.moved((180, 0), 1040, false), "a real movement");
        assert!(!path.moved((400, 0), 2000, false) || path.long >= 160);
        let mut path = Path::default();
        path.moved((0, 0), 1000, true);
        assert!(!path.moved((150, 0), 1020, true), "the hand that leaves after a yes");
    }
    #[test]
    fn the_keys_of_the_mac_have_their_own_here() {
        assert_eq!(virtual_key(6), Some(VK_Z));
        assert_eq!(virtual_key(36), Some(VK_RETURN));
        assert_eq!(virtual_key(89), Some(VK_NUMPAD7));
        assert_eq!(modifiers(0x10_0000 | 0x2_0000), [VK_CONTROL, VK_SHIFT]);
        assert_eq!(modifiers(0), []);
        assert!(virtual_key(999).is_none());
    }
}
