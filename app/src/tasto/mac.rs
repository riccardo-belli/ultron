//! macOS: an event tap, which the Accessibility permission allows.
use super::{BACKSLASH, ENABLED, Key, MARK, TEST_MARK, Taps, Then};
use objc2_core_foundation::{kCFRunLoopCommonModes, kCFRunLoopDefaultMode, CFMachPort, CFRetained, CFRunLoop};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy,
    CGEventType,
};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

struct Watcher {
    taps: Taps,
    /// Key code of the "\" that waits. It depends on the keyboard.
    code: u16,
    tap: Option<CFRetained<CFMachPort>>,
    toggle: Box<dyn Fn()>,
}

fn is_backslash(event: &CGEvent) -> bool {
    let modifiers = CGEventFlags::MaskCommand | CGEventFlags::MaskControl | CGEventFlags::MaskAlternate | CGEventFlags::MaskShift;
    if CGEvent::flags(Some(event)).intersects(modifiers) {
        return false;
    }
    let (mut length, mut text) = (0, [0u16; 4]);
    unsafe { CGEvent::keyboard_get_unicode_string(Some(event), text.len() as _, &mut length, text.as_mut_ptr()) };
    length == 1 && text[0] == BACKSLASH
}

/// Keys pressed by a program, Ultron included, are never a shortcut.
fn from_keyboard(event: &CGEvent) -> bool {
    let field = |field| CGEvent::integer_value_field(Some(event), field);
    let mark = TEST_MARK.load(Ordering::Relaxed);
    field(CGEventField::EventSourceUnixProcessID) == 0 || (mark != 0 && field(CGEventField::EventSourceUserData) == mark)
}

fn typed(code: u16) -> [Option<CFRetained<CGEvent>>; 2] {
    [true, false].map(|down| {
        let event = CGEvent::new_keyboard_event(None, code, down);
        // Shift may already be down for the next character.
        CGEvent::set_flags(event.as_deref(), CGEventFlags::empty());
        event
    })
}

unsafe extern "C-unwind" fn on_event(proxy: CGEventTapProxy, kind: CGEventType, event: NonNull<CGEvent>, watcher: *mut c_void) -> *mut CGEvent {
    // The tap lives as long as the thread that owns the watcher, and calls back on that thread only.
    let watcher = unsafe { &mut *watcher.cast::<Watcher>() };
    let pass = event.as_ptr();
    let event = unsafe { event.as_ref() };
    if kind == CGEventType::TapDisabledByTimeout || kind == CGEventType::TapDisabledByUserInput {
        // macOS also says this when we turn it off.
        if let Some(tap) = watcher.tap.as_ref().filter(|_| ENABLED.load(Ordering::Acquire)) {
            CGEvent::tap_enable(tap, true);
        }
        return pass;
    }
    if !from_keyboard(event) {
        return pass;
    }
    let key = match (is_backslash(event), kind) {
        (true, CGEventType::KeyDown) => Key::Backslash {
            repeat: CGEvent::integer_value_field(Some(event), CGEventField::KeyboardEventAutorepeat) != 0,
        },
        (true, CGEventType::KeyUp) => Key::BackslashUp,
        (false, CGEventType::KeyDown) => Key::Other,
        _ => return pass,
    };
    match watcher.taps.on(key, Instant::now()) {
        Then::Pass => pass,
        Then::Swallow => {
            watcher.code = CGEvent::integer_value_field(Some(event), CGEventField::KeyboardEventKeycode) as u16;
            std::ptr::null_mut()
        }
        Then::Toggle => {
            (watcher.toggle)();
            std::ptr::null_mut()
        }
        then @ (Then::TypeFirst | Then::TypeFirstAndWait) => {
            for event in typed(watcher.code) {
                unsafe { CGEvent::tap_post_event(proxy, event.as_deref()) };
            }
            if then == Then::TypeFirst { pass } else { std::ptr::null_mut() }
        }
    }
}

/// Two presses for the live test, marked so that they count as made by hand.
pub fn prova() {
    TEST_MARK.store(MARK, Ordering::Relaxed);
    for _ in 0..2 {
        for down in [true, false] {
            let event = CGEvent::new_keyboard_event(None, 10, down);
            CGEvent::set_flags(event.as_deref(), CGEventFlags::empty());
            unsafe { CGEvent::keyboard_set_unicode_string(event.as_deref(), 1, &BACKSLASH) };
            CGEvent::set_integer_value_field(event.as_deref(), CGEventField::EventSourceUserData, MARK);
            CGEvent::post(CGEventTapLocation::HIDEventTap, event.as_deref());
            std::thread::sleep(Duration::from_millis(45));
        }
    }
}

/// Calls `toggle` at every double press while `enable` is on. macOS allows it once the app has the
/// Accessibility permission, which may arrive later.
pub fn watch(app: &tauri::AppHandle, toggle: impl Fn() + Send + 'static) {
    let _ = app.run_on_main_thread(move || {
        // macOS names the keys on other threads only after it has done so once on the main one.
        let [press, _] = typed(0);
        let _ = press.as_deref().is_some_and(is_backslash);
        run(toggle);
    });
}

fn run(toggle: impl Fn() + Send + 'static) {
    let _ = std::thread::Builder::new().name("double-tap".into()).spawn(move || {
        // Never freed: the tap keeps this address, and both last until the app closes.
        let shared = Box::into_raw(Box::new(Watcher { taps: Taps::default(), code: 0, tap: None, toggle: Box::new(toggle) }));
        let mut listening = false;
        loop {
            // Callbacks only run inside `run_in_mode`, when this reference is no longer in use.
            let watcher = unsafe { &mut *shared };
            let wanted = ENABLED.load(Ordering::Acquire);
            if wanted && watcher.tap.is_none() {
                watcher.tap = listen(shared);
                listening = watcher.tap.is_some();
            }
            let Some(tap) = &watcher.tap else {
                std::thread::sleep(Duration::from_secs(2));
                continue;
            };
            if listening != wanted {
                CGEvent::tap_enable(tap, wanted);
                listening = wanted;
            }
            if watcher.taps.expired(Instant::now()) {
                for event in typed(watcher.code) {
                    CGEvent::post(CGEventTapLocation::SessionEventTap, event.as_deref());
                }
            }
            let pause = if watcher.taps.first.is_some() { 0.03 } else { 1.0 };
            CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, pause, true);
        }
    });
}

fn listen(watcher: *mut Watcher) -> Option<CFRetained<CFMachPort>> {
    let keys = (1u64 << CGEventType::KeyDown.0) | (1u64 << CGEventType::KeyUp.0);
    let tap = unsafe {
        CGEvent::tap_create(CGEventTapLocation::SessionEventTap, CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default, keys, Some(on_event), watcher.cast())
    }?;
    let source = CFMachPort::new_run_loop_source(None, Some(&tap), 0)?;
    CFRunLoop::current()?.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    Some(tap)
}
