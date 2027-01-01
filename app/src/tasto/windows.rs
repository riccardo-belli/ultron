//! Windows: a low-level keyboard hook, which needs no permission. Windows does not call it while a program
//! run as administrator is in front.
use super::{BACKSLASH, ENABLED, Key, MARK, TEST_MARK, Taps, Then};
use crate::sistema::NOSTRO;
use std::cell::RefCell;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, HKL, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_CHAR, MapVirtualKeyExW, SendInput,
    VIRTUAL_KEY, VK_CAPITAL, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NUMLOCK, VK_PACKET, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SCROLL, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetWindowThreadProcessId, HHOOK, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, LLKHF_UP, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL,
};

/// Windows drops a hook without a word when the computer was too busy to answer in time.
const AGAIN: Duration = Duration::from_secs(60);
/// A held key repeats within this time. After it, a press is a new one even if its release got lost.
const REPEATS: Duration = Duration::from_millis(1200);

struct Watcher {
    taps: Taps,
    /// The "\" that is down, and when it last said so.
    held: Option<(u32, Instant)>,
    /// The double press is told from another thread: this one has to answer Windows at once.
    toggle: std::sync::mpsc::Sender<()>,
}

thread_local! {
    /// Windows calls the hook on the thread that set it.
    static WATCHER: RefCell<Option<Watcher>> = const { RefCell::new(None) };
}

fn down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0.into()) < 0 }
}

/// The keyboard of the window in front: each window has its own.
fn layout() -> HKL {
    unsafe {
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
        if layout.is_invalid() { GetKeyboardLayout(0) } else { layout }
    }
}

/// The key that gives "\" by itself. On the Italian keyboard it is left of 1, on the American one above Enter.
fn gives_backslash(key: u32, scan: u32, layout: HKL) -> bool {
    if key == u32::from(VK_PACKET.0) {
        return scan == u32::from(BACKSLASH);
    }
    unsafe { MapVirtualKeyExW(key, MAPVK_VK_TO_CHAR, Some(layout)) == u32::from(BACKSLASH) }
}

fn modifier(key: u32) -> bool {
    [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN, VK_CAPITAL, VK_NUMLOCK, VK_SCROLL].iter().any(|m| u32::from(m.0) == key)
}

impl Watcher {
    /// What this event is for the double press.
    fn read(&mut self, event: &KBDLLHOOKSTRUCT, now: Instant) -> Option<Key> {
        let up = event.flags.contains(LLKHF_UP);
        // The release belongs to its press, whatever else is down by then.
        if up {
            return self.held.take_if(|(key, _)| *key == event.vkCode).map(|_| Key::BackslashUp);
        }
        if let Some((key, last)) = &mut self.held
            && *key == event.vkCode
            && now.duration_since(std::mem::replace(last, now)) <= REPEATS
        {
            return Some(Key::Backslash { repeat: true });
        }
        if modifier(event.vkCode) {
            return None;
        }
        let plain = ![VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(down);
        if plain && gives_backslash(event.vkCode, event.scanCode, layout()) {
            self.held = Some((event.vkCode, now));
            return Some(Key::Backslash { repeat: false });
        }
        Some(Key::Other)
    }

    /// True when the event must not reach the app in front.
    fn takes(&mut self, event: &KBDLLHOOKSTRUCT) -> bool {
        let now = Instant::now();
        let Some(key) = self.read(event, now) else { return false };
        match self.taps.on(key, now) {
            Then::Pass => false,
            Then::Swallow => true,
            Then::Toggle => {
                let _ = self.toggle.send(());
                true
            }
            Then::TypeFirst => {
                // What we send now arrives after this event, so the event itself waits and goes last.
                let [press, release] = typed(NOSTRO);
                let mut flags = KEYBD_EVENT_FLAGS(0);
                if event.flags.contains(LLKHF_EXTENDED) {
                    flags |= KEYEVENTF_EXTENDEDKEY;
                }
                send(&[press, release, input(VIRTUAL_KEY(event.vkCode as u16), event.scanCode as u16, flags, NOSTRO)])
            }
            Then::TypeFirstAndWait => {
                send(&typed(NOSTRO));
                true
            }
        }
    }
}

fn input(key: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS, mark: usize) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: mark } } }
}

/// "\" as a character: Shift may already be down for the next one, and it changes nothing here.
fn typed(mark: usize) -> [INPUT; 2] {
    [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP].map(|flags| input(VIRTUAL_KEY(0), BACKSLASH, flags, mark))
}

fn send(inputs: &[INPUT]) -> bool {
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) as usize == inputs.len() }
}

/// Keys sent by a program, Ultron included, are never a shortcut.
fn from_keyboard(event: &KBDLLHOOKSTRUCT) -> bool {
    let mark = TEST_MARK.load(Ordering::Relaxed);
    !event.flags.contains(LLKHF_INJECTED) || (mark != 0 && event.dwExtraInfo == mark as usize)
}

unsafe extern "system" fn on_event(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 && ENABLED.load(Ordering::Acquire) {
        let event = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        // Sending a key calls this again on this very thread: a busy watcher lets it through.
        if from_keyboard(event) && WATCHER.with(|w| w.try_borrow_mut().is_ok_and(|mut w| w.as_mut().is_some_and(|w| w.takes(event)))) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// Two presses for the live test, marked so that they count as made by hand.
pub fn prova() {
    TEST_MARK.store(MARK, Ordering::Relaxed);
    for _ in 0..2 {
        for event in typed(MARK as usize) {
            send(&[event]);
            std::thread::sleep(Duration::from_millis(45));
        }
    }
}

fn listen() -> Option<HHOOK> {
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_event), Some(module.into()), 0).ok()
    }
}

fn stop(hook: Option<HHOOK>) {
    if let Some(hook) = hook {
        let _ = unsafe { UnhookWindowsHookEx(hook) };
    }
}

/// Calls `toggle` at every double press while `enable` is on.
pub fn watch(_: &tauri::AppHandle, toggle: impl Fn() + Send + 'static) {
    let (tell, told) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().name("toggle".into()).spawn(move || told.iter().for_each(|()| toggle()));
    let _ = std::thread::Builder::new().name("double-tap".into()).spawn(move || {
        WATCHER.set(Some(Watcher { taps: Taps::default(), held: None, toggle: tell }));
        let (mut hook, mut since) = (None, Instant::now());
        loop {
            let waiting = WATCHER.with_borrow_mut(|w| w.as_mut().is_some_and(|w| {
                if w.taps.expired(Instant::now()) {
                    send(&typed(NOSTRO));
                }
                w.taps.first.is_some()
            }));
            if !ENABLED.load(Ordering::Acquire) {
                stop(hook.take());
            } else if hook.is_none() || (!waiting && since.elapsed() > AGAIN) {
                // The new one comes first, so that no key goes by unseen.
                let new = listen();
                if new.is_some() {
                    stop(hook.take());
                    hook = new;
                }
                since = Instant::now();
            }
            let pause = if waiting { 30 } else { 1000 };
            unsafe {
                // Windows calls the hook from here.
                MsgWaitForMultipleObjectsEx(None, pause, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{ACTIVATE_KEYBOARD_LAYOUT_FLAGS, LoadKeyboardLayoutW, VK_OEM_2, VK_OEM_5};
    use windows::Win32::UI::WindowsAndMessaging::KBDLLHOOKSTRUCT_FLAGS;
    use windows::core::w;

    #[test]
    fn the_key_is_found_by_its_character() {
        for (name, key) in [(w!("00000410"), VK_OEM_5), (w!("00000409"), VK_OEM_5)] {
            let layout = unsafe { LoadKeyboardLayoutW(name, ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0)) }.expect("layout");
            assert!(gives_backslash(key.0.into(), 0, layout));
            assert!(!gives_backslash(VK_OEM_2.0.into(), 0, layout) && !gives_backslash(u32::from(b'A'), 0, layout));
        }
        assert!(gives_backslash(VK_PACKET.0.into(), u32::from(BACKSLASH), layout()) && !gives_backslash(VK_PACKET.0.into(), 47, layout()));
    }

    #[test]
    fn a_held_key_repeats_and_its_release_is_its_own() {
        let (tell, told) = std::sync::mpsc::channel();
        let mut watcher = Watcher { taps: Taps::default(), held: None, toggle: tell };
        let event = |flags: u32| KBDLLHOOKSTRUCT { vkCode: VK_PACKET.0.into(), scanCode: BACKSLASH.into(), flags: KBDLLHOOKSTRUCT_FLAGS(flags), time: 0, dwExtraInfo: 0 };
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(watcher.read(&event(0), at(0)), Some(Key::Backslash { repeat: false }));
        assert_eq!(watcher.read(&event(0), at(600)), Some(Key::Backslash { repeat: true }));
        assert_eq!(watcher.read(&event(LLKHF_UP.0), at(700)), Some(Key::BackslashUp));
        assert_eq!(watcher.read(&event(LLKHF_UP.0), at(710)), None);
        assert_eq!(watcher.read(&event(0), at(800)), Some(Key::Backslash { repeat: false }));
        // The release got lost: much later it is a new press.
        assert_eq!(watcher.read(&event(0), at(3000)), Some(Key::Backslash { repeat: false }));
        assert!(told.try_recv().is_err());
    }
}
