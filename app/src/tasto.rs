//! The "\" key pressed twice, from any app. The first press waits for the second one before it
//! reaches the app in front, so that a shortcut types nothing and a single "\" still works.
//! Every other key passes at once and is neither kept nor written anywhere.
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::{prova, watch};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{prova, watch};

/// Long enough for two relaxed presses, short enough that a typed "\" does not seem lost.
const WITHIN: Duration = Duration::from_millis(500);
const BACKSLASH: u16 = b'\\' as u16;

static ENABLED: AtomicBool = AtomicBool::new(false);
/// The live test sets this, and its presses that carry the same mark count as made by hand.
static TEST_MARK: AtomicI64 = AtomicI64::new(0);

/// The mark itself.
const MARK: i64 = 0x55_4c_54;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Key {
    Backslash { repeat: bool },
    BackslashUp,
    Other,
}

#[derive(Debug, PartialEq)]
enum Then {
    Pass,
    /// Keeps the event from the app in front.
    Swallow,
    Toggle,
    /// Types the "\" that was waiting, then lets the event through.
    TypeFirst,
    /// Types the "\" that was waiting for too long. The new one waits in its place.
    TypeFirstAndWait,
}

#[derive(Default)]
struct Taps {
    first: Option<Instant>,
    /// The press was swallowed, so its release has to be too.
    release: bool,
}

impl Taps {
    fn on(&mut self, key: Key, now: Instant) -> Then {
        match key {
            Key::Backslash { repeat: true } if self.release => Then::Swallow,
            Key::Backslash { repeat: true } => Then::Pass,
            Key::Backslash { repeat: false } => {
                self.release = true;
                match self.first.take() {
                    Some(first) if now.duration_since(first) <= WITHIN => Then::Toggle,
                    late => {
                        self.first = Some(now);
                        if late.is_some() { Then::TypeFirstAndWait } else { Then::Swallow }
                    }
                }
            }
            Key::BackslashUp if std::mem::take(&mut self.release) => Then::Swallow,
            Key::BackslashUp => Then::Pass,
            Key::Other if self.first.take().is_some() => Then::TypeFirst,
            Key::Other => Then::Pass,
        }
    }

    /// True once, when no second press came.
    fn expired(&mut self, now: Instant) -> bool {
        self.first.take_if(|first| now.duration_since(*first) > WITHIN).is_some()
    }
}

/// Turns the shortcut on or off. Off means that no key goes through this app at all.
pub fn enable(on: bool) {
    ENABLED.store(on, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOWN: Key = Key::Backslash { repeat: false };

    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn two_quick_presses_toggle_and_type_nothing() {
        let (start, mut taps) = (Instant::now(), Taps::default());
        for (key, ms, then) in [
            (DOWN, 0, Then::Swallow), (Key::BackslashUp, 60, Then::Swallow),
            (DOWN, 200, Then::Toggle), (Key::BackslashUp, 260, Then::Swallow),
        ] {
            assert_eq!(taps.on(key, at(start, ms)), then, "{key:?} at {ms}");
        }
        assert!(!taps.expired(at(start, 900)), "nothing is left to type");
        assert_eq!(taps.on(DOWN, at(start, 1000)), Then::Swallow, "a third press starts again");
    }

    #[test]
    fn a_single_press_is_typed_late_but_once() {
        let (start, mut taps) = (Instant::now(), Taps::default());
        taps.on(DOWN, start);
        taps.on(Key::BackslashUp, at(start, 50));
        assert!(!taps.expired(at(start, 450)));
        assert!(taps.expired(at(start, 510)) && !taps.expired(at(start, 550)));
        // Two slow presses are two characters, also when nobody has looked in between.
        assert_eq!(taps.on(DOWN, at(start, 600)), Then::Swallow);
        assert_eq!(taps.on(DOWN, at(start, 1101)), Then::TypeFirstAndWait);
        assert!(taps.expired(at(start, 1610)) && !taps.expired(at(start, 1620)));
    }

    #[test]
    fn typing_goes_on_in_order_and_a_held_key_does_not_toggle() {
        let (start, mut taps) = (Instant::now(), Taps::default());
        assert_eq!(taps.on(Key::Other, start), Then::Pass);
        taps.on(DOWN, at(start, 10));
        assert_eq!(taps.on(Key::Other, at(start, 80)), Then::TypeFirst, "\\n keeps its order");
        assert_eq!(taps.on(Key::BackslashUp, at(start, 90)), Then::Swallow);
        assert_eq!(taps.on(DOWN, at(start, 120)), Then::Swallow, "the presses around another key are not a pair");
        assert_eq!(taps.on(Key::Backslash { repeat: true }, at(start, 200)), Then::Swallow);
        assert!(taps.expired(at(start, 630)));
        assert_eq!(taps.on(Key::BackslashUp, at(start, 700)), Then::Swallow);
        assert_eq!(taps.on(Key::BackslashUp, at(start, 710)), Then::Pass);
    }
}
