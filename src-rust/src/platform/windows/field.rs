//! The field with the cursor, and the clipboard lent for a moment.
use super::*;
use ::windows::Win32::{
    Foundation::{GlobalFree, HANDLE, HGLOBAL},
    System::{DataExchange::*, Memory::*},
};
use std::sync::Mutex;

/// What holds the cursor in that app, when the app is in front.
unsafe fn focused(eyes: &see::Eyes, process: u32) -> Option<see::Seen> {
    active(process).then(|| eyes.focused().ok()).flatten()
}
fn value(process: u32) -> Option<String> {
    unsafe {
        let eyes = see::Eyes::open().ok()?;
        // It has to go before COM does, and a value at the end of a block goes after everything else.
        let field = focused(&eyes, process)?;
        field.value(60_000)
    }
}
fn blank(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{fffc}')
}
fn squeeze(s: &str) -> String {
    s.chars().filter(|c| !blank(*c)).collect()
}
/// What a field holds next to these words, after the "@name" a reply may open with:
/// 0 nothing, 1 exactly them, 2 only their beginning or a stray "\", 3 something else.
fn compare(value: &str, text: &str) -> i32 {
    let (wanted, whole) = (squeeze(text), squeeze(value));
    let trimmed = value.trim_matches(blank);
    let rest = if trimmed.starts_with('@') { trimmed.find(blank).map_or(String::new(), |end| squeeze(&trimmed[end..])) } else { whole.clone() };
    if rest.is_empty() {
        0
    } else if rest == wanted || whole == wanted {
        1
    } else if rest.chars().count() < 5 && rest.chars().all(|c| c == '\\') || wanted.starts_with(&rest) || wanted.starts_with(&whole) {
        2
    } else {
        3
    }
}
fn draft(process: u32, text: &str) -> i32 {
    value(process).map_or(-1, |v| compare(&v, text))
}
/// Whether the field with the cursor holds these words and no others.
pub fn focused_holds(process: u32, text: &str) -> bool {
    draft(process, text) == 1
}
/// The field holds nothing but "\", left there by a double press that was too slow.
pub(super) fn only_backslashes(process: u32) -> bool {
    value(process).is_some_and(|v| {
        let v = v.trim();
        !v.is_empty() && v.len() < 5 && v.chars().all(|c| c == '\\')
    })
}
/// True when what is in the reply box is ours and gives way, an error when somebody else wrote it.
pub(super) fn reply_gives_way(process: u32) -> Result<bool> {
    // The browser calls a box empty for a few hundredths of a second after the cursor enters it.
    let read = |after: u64| -> Vec<i32> {
        thread::sleep(Duration::from_millis(after));
        let now = value(process);
        ours().iter().map(|t| now.as_deref().map_or(-1, |v| compare(v, t))).collect()
    };
    let mut found = read(120);
    if found.contains(&3) {
        found = read(80);
    }
    if found.iter().any(|f| matches!(f, 1 | 2)) {
        return Ok(true);
    }
    ensure!(!found.contains(&3), "The reply box already holds other words");
    Ok(false)
}
/// Whether the keyboard writes in the text field at this point.
pub(super) fn writes_at(process: u32, at: (f64, f64)) -> bool {
    unsafe {
        let Ok(eyes) = see::Eyes::open() else { return false };
        focused(&eyes, process).is_some_and(|e| !e.password && (e.editable || matches!(e.role, "AXWebArea" | "AXGroup") && e.rect.contains(at)))
    }
}
/// The field that has the cursor: 1 when it can be written in, -1 when there is none, -2 for a terminal.
fn caret(process: u32) -> i32 {
    unsafe {
        let front = GetAncestor(GetForegroundWindow(), GA_ROOT);
        if matches!(apps::class(front).as_str(), "ConsoleWindowClass" | "CASCADIA_HOSTING_WINDOW_CLASS" | "mintty") {
            return -2;
        }
        let Ok(eyes) = see::Eyes::open() else { return -1 };
        let Some(field) = focused(&eyes, process) else { return -1 };
        // Editors such as VS Code keep a terminal in the same window: only its field says so.
        if [field.name.clone(), field.help(), field.class()].iter().any(|t| t.to_lowercase().contains("terminal") || t.to_lowercase().contains("xterm")) {
            return -2;
        }
        if field.editable && !field.password { 1 } else { -1 }
    }
}
/// The field belongs to one of the newer apps of Windows, like the Notepad of Windows 11. They look at the
/// keyboard after the fact: letters typed in a hurry come out as the last one, or without their capital.
pub(super) fn reads_late(process: u32) -> bool {
    unsafe {
        let Ok(eyes) = see::Eyes::open() else { return false };
        let Some(field) = focused(&eyes, process) else { return false };
        field.class().starts_with("RichEditD2D") || matches!(field.framework().as_str(), "XAML" | "WinUI")
    }
}
/// The cursor is in a text field of that app: not a password, not a terminal.
pub fn in_field(process: u32) -> bool {
    RUNNING.load(Ordering::Acquire) && active(process) && caret(process) == 1
}
/// Puts text in the field with the cursor, whole lines included.
pub fn paste(process: u32, text: &str) -> Pasted {
    if !RUNNING.load(Ordering::Acquire) || !active(process) {
        return Pasted::WindowChanged;
    }
    match caret(process) {
        1 => {}
        -2 => return Pasted::Terminal,
        _ => return Pasted::NoField,
    }
    let wanted = squeeze(text);
    let times = || if wanted.is_empty() { 0 } else { value(process).map_or(0, |v| squeeze(&v).matches(&wanted).count()) };
    let already = times();
    let Ok(loan) = lend_clipboard(text) else { return Pasted::NoField };
    if !active(process) || chord(&[VK_CONTROL], VK_V).is_err() {
        return Pasted::WindowChanged;
    }
    // The clipboard goes back only when the app has read it: a slow one would paste the old words.
    let since = Instant::now();
    let mut there = false;
    while !there && since.elapsed() < Duration::from_millis(1400) {
        thread::sleep(Duration::from_millis(60));
        there = times() > already;
    }
    if there {
        thread::sleep(Duration::from_millis(120));
    }
    drop(loan);
    if there { Pasted::Seen } else { Pasted::Sent }
}

/// The clipboard, open for this thread. Another program may be holding it for a moment.
struct Board(HWND);
impl Board {
    unsafe fn open() -> Result<Self> {
        let none = PCWSTR::null();
        let window = CreateWindowExW(WINDOW_EX_STYLE(0), ::windows::core::w!("STATIC"), none, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None)?;
        for _ in 0..40 {
            if OpenClipboard(Some(window)).is_ok() {
                return Ok(Self(window));
            }
            thread::sleep(Duration::from_millis(12));
        }
        let _ = DestroyWindow(window);
        bail!("The clipboard is in use by another app")
    }
    /// Everything in it that is made of bytes. Windows remakes the pictures from those.
    unsafe fn read(&self) -> Vec<(u32, Vec<u8>)> {
        const MOST: usize = 96 << 20;
        let (mut all, mut size, mut format) = (Vec::new(), 0, 0);
        loop {
            format = EnumClipboardFormats(format);
            if format == 0 {
                return all;
            }
            // Handles of drawings, and what belongs to the program that copied.
            if matches!(format, 2 | 3 | 9 | 14 | 0x80..=0x8e | 0x200..=0x3ff) || live_object(format) {
                continue;
            }
            let Ok(handle) = GetClipboardData(format) else { continue };
            let memory = HGLOBAL(handle.0);
            let (len, at) = (GlobalSize(memory), GlobalLock(memory));
            if !at.is_null() {
                if size + len <= MOST {
                    all.push((format, std::slice::from_raw_parts(at.cast::<u8>(), len).to_vec()));
                    size += len;
                }
                let _ = GlobalUnlock(memory);
            }
        }
    }
    unsafe fn write(&self, all: &[(u32, Vec<u8>)]) -> Result<()> {
        EmptyClipboard()?;
        for (format, bytes) in all {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1))?;
            let at = GlobalLock(memory);
            if at.is_null() {
                let _ = GlobalFree(Some(memory));
                continue;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), at.cast::<u8>(), bytes.len());
            let _ = GlobalUnlock(memory);
            if SetClipboardData(*format, Some(HANDLE(memory.0))).is_err() {
                let _ = GlobalFree(Some(memory));
            }
        }
        Ok(())
    }
}
impl Drop for Board {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
            let _ = DestroyWindow(self.0);
        }
    }
}
/// Formats that point back to the program that copied, useless once it has let go.
unsafe fn live_object(format: u32) -> bool {
    let mut buf = [0u16; 80];
    let n = GetClipboardFormatNameW(format, &mut buf);
    n > 0 && matches!(String::from_utf16_lossy(&buf[..n as usize]).as_str(), "DataObject" | "Ole Private Data" | "OleClipboardPersistOnFlush" | "Object Descriptor" | "Link Source" | "Link Source Descriptor" | "Embed Source" | "Embedded Object")
}
/// Clipboard histories skip what carries these marks.
unsafe fn passing() -> Vec<(u32, Vec<u8>)> {
    [::windows::core::w!("ExcludeClipboardContentFromMonitorProcessing"), ::windows::core::w!("CanIncludeInClipboardHistory"), ::windows::core::w!("CanUploadToCloudClipboard")]
        .into_iter()
        .map(|name| (RegisterClipboardFormatW(name), vec![0u8; 4]))
        .filter(|(format, _)| *format != 0)
        .collect()
}
struct Lent {
    loans: u32,
    at: u32,
    kept: Vec<(u32, Vec<u8>)>,
}
static LENT: Mutex<Lent> = Mutex::new(Lent { loans: 0, at: 0, kept: Vec::new() });
/// The clipboard holds these words until the loan is dropped, then what the user had copied.
pub struct Loan(());
pub fn lend_clipboard(text: &str) -> Result<Loan> {
    const UNICODE_TEXT: u32 = 13;
    let mut lent = LENT.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        let board = Board::open()?;
        // During another loan the clipboard holds our own words: what the user had is already kept.
        let ours = lent.loans > 0 && GetClipboardSequenceNumber() == lent.at;
        let kept = if ours { Vec::new() } else { board.read() };
        let line: Vec<u8> = text.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        board.write(&[vec![(UNICODE_TEXT, line)], passing()].concat())?;
        drop(board);
        if !ours {
            lent.kept = kept;
        }
        lent.loans += 1;
        lent.at = GetClipboardSequenceNumber();
    }
    Ok(Loan(()))
}
fn give_back(all: bool) {
    let mut lent = LENT.lock().unwrap_or_else(|e| e.into_inner());
    if lent.loans == 0 {
        return;
    }
    lent.loans = if all { 0 } else { lent.loans - 1 };
    if lent.loans > 0 {
        return;
    }
    let kept = std::mem::take(&mut lent.kept);
    unsafe {
        if let Ok(board) = Board::open() {
            // The user may have copied something else in the meantime.
            if GetClipboardSequenceNumber() == lent.at {
                let _ = board.write(&if kept.is_empty() { kept } else { [kept, passing()].concat() });
            }
        }
    }
}
impl Drop for Loan {
    fn drop(&mut self) {
        give_back(false)
    }
}
/// The clipboard goes back to the user now, whoever still holds it. For when the app closes.
pub fn end_loans() {
    give_back(true)
}
#[cfg(test)]
mod tests {
    use super::compare;
    #[test]
    fn a_reply_gives_way_only_to_its_own_words() {
        assert_eq!(compare("@marco-b27 ", "Grazie mille"), 0);
        assert_eq!(compare("@marco-b27 Grazie\u{a0}mille", "Grazie mille"), 1);
        assert_eq!(compare("Grazie", "Grazie mille"), 2);
        assert_eq!(compare("\\\\", "Grazie mille"), 2);
        assert_eq!(compare("Ci vediamo domani", "Grazie mille"), 3);
    }
}
