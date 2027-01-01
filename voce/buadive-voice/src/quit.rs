//! Quitting the app while the speech model is loaded.
//!
//! The Metal library aborts when the process ends and a model is still in memory, so macOS says that
//! the app "quit unexpectedly". The worker that owns the model cannot be waited for from there. The
//! system takes everything back anyway, so the process ends before the library cleans up.
//!
//! On Windows the driver of the graphics card has the same trouble, and `std::process::exit` leaves no
//! place to step in. There the app ends with `now`.

#[cfg(unix)]
use std::ffi::c_int;
#[cfg(unix)]
use std::sync::Once;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

static IS_APP: AtomicBool = AtomicBool::new(false);
static LOADED: AtomicUsize = AtomicUsize::new(0);

#[cfg(unix)]
unsafe extern "C" {
    fn atexit(run: extern "C" fn()) -> c_int;
    fn _exit(code: c_int) -> !;
}

#[cfg(unix)]
extern "C" fn leave() {
    if LOADED.load(SeqCst) > 0 {
        unsafe { _exit(0) }
    }
}

/// Ends the app at once, whatever the speech model is doing. The last thing to call.
pub fn now(code: i32) -> ! {
    #[cfg(windows)]
    if IS_APP.load(SeqCst) && LOADED.load(SeqCst) > 0 {
        use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
        let _ = unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
    }
    std::process::exit(code)
}

/// For the app with a window. Commands keep the normal way out, which reports their exit code.
pub fn allow_quit_while_listening() {
    IS_APP.store(true, SeqCst);
}

/// Call it after the model is in memory: what is registered last runs first.
pub(crate) fn model_loaded() {
    LOADED.fetch_add(1, SeqCst);
    #[cfg(unix)]
    if IS_APP.load(SeqCst) {
        static REGISTER: Once = Once::new();
        REGISTER.call_once(|| { unsafe { atexit(leave) }; });
    }
}

pub(crate) fn model_closed() {
    LOADED.fetch_sub(1, SeqCst);
}

#[cfg(test)]
mod tests {
    use buadive_core::VoiceConfig;

    /// The test starts itself again and looks at how that process ends.
    #[test]
    #[ignore = "loads the installed speech model"]
    fn quitting_with_the_model_loaded_is_not_a_crash() {
        const CHILD: &str = "BUADIVE_TEST_QUIT";
        if std::env::var_os(CHILD).is_some() {
            if std::env::var(CHILD).unwrap() == "app" { super::allow_quit_while_listening(); }
            let (ready, wait) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let engine = crate::TranscribeEngine::load_for_voice(&VoiceConfig::default()).unwrap();
                ready.send(()).unwrap();
                std::thread::sleep(std::time::Duration::from_secs(30));
                drop(engine);
            });
            wait.recv().unwrap();
            super::now(0);
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "quit::tests::quitting_with_the_model_loaded_is_not_a_crash"])
            .env(CHILD, "app").status().unwrap();
        assert!(status.success(), "{status}");
    }
}
