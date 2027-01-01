//! What is on the screen: the controls of a window, what is under the pointer, and pictures.
use super::*;
use ::windows::Win32::{Graphics::Gdi::*, System::Variant::VARIANT};
use std::{collections::HashMap, sync::Mutex};

/// UI Automation for one job. An app that does not answer is left after a moment.
pub(super) struct Eyes {
    pub api: IUIAutomation,
    _com: Apartment,
}
impl Eyes {
    pub unsafe fn open() -> Result<Self> {
        let _com = Apartment::open()?;
        let api: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
            .or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER))?;
        if let Ok(limits) = api.cast::<IUIAutomation2>() {
            let _ = limits.SetConnectionTimeout(700);
            let _ = limits.SetTransactionTimeout(1500);
        }
        Ok(Self { api, _com })
    }
    /// Everything worth knowing about an element, read in one trip.
    pub unsafe fn cache(&self) -> Result<IUIAutomationCacheRequest> {
        let cache = self.api.CreateCacheRequest()?;
        for id in [
            UIA_ControlTypePropertyId, UIA_NamePropertyId, UIA_BoundingRectanglePropertyId, UIA_IsEnabledPropertyId,
            UIA_IsOffscreenPropertyId, UIA_IsPasswordPropertyId, UIA_IsKeyboardFocusablePropertyId, UIA_AriaRolePropertyId,
            UIA_FrameworkIdPropertyId, UIA_ProcessIdPropertyId, UIA_HelpTextPropertyId, UIA_ValueValuePropertyId,
            UIA_ValueIsReadOnlyPropertyId, UIA_IsValuePatternAvailablePropertyId, UIA_IsTextPatternAvailablePropertyId,
            UIA_IsInvokePatternAvailablePropertyId, UIA_ClassNamePropertyId,
        ] {
            cache.AddProperty(id)?;
        }
        cache.AddPattern(UIA_ValuePatternId)?;
        cache.AddPattern(UIA_TextPatternId)?;
        Ok(cache)
    }
    pub unsafe fn focused(&self) -> Result<Seen> {
        Ok(Seen::of(self.api.GetFocusedElementBuildCache(&self.cache()?)?))
    }
    unsafe fn at(&self, x: f64, y: f64) -> Result<Seen> {
        let point = POINT { x: x.round() as i32, y: y.round() as i32 };
        Ok(Seen::of(self.api.ElementFromPointBuildCache(point, &self.cache()?)?))
    }
    unsafe fn parent(&self, of: &Seen) -> Option<Seen> {
        let walker = self.api.ControlViewWalker().ok()?;
        walker.GetParentElementBuildCache(&of.element, &self.cache().ok()?).ok().map(|e| Seen::of(e))
    }
}
/// One element, with the same names of roles as on a Mac.
pub(super) struct Seen {
    element: IUIAutomationElement,
    pub role: &'static str,
    pub name: String,
    pub rect: Rect,
    pub pid: u32,
    pub editable: bool,
    pub password: bool,
}
impl Seen {
    unsafe fn flag(e: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> bool {
        e.GetCachedPropertyValue(id).ok().and_then(|v| bool::try_from(&v).ok()).unwrap_or(false)
    }
    unsafe fn text(e: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> String {
        e.GetCachedPropertyValue(id).ok().and_then(|v| BSTR::try_from(&v).ok()).map(|s| s.to_string()).unwrap_or_default()
    }
    pub unsafe fn of(element: IUIAutomationElement) -> Self {
        let e = &element;
        let kind = e.CachedControlType().unwrap_or_default();
        let aria = e.CachedAriaRole().unwrap_or_default().to_string().to_lowercase();
        let web = matches!(e.CachedFrameworkId().unwrap_or_default().to_string().as_str(), "Chrome" | "Gecko");
        let writes = Self::flag(e, UIA_IsValuePatternAvailablePropertyId) && !Self::flag(e, UIA_ValueIsReadOnlyPropertyId);
        let reachable = e.CachedIsKeyboardFocusable().is_ok_and(|b| b.as_bool());
        let (role, editable) = role(kind, &aria, web, writes, reachable, Self::flag(e, UIA_IsTextPatternAvailablePropertyId), Self::flag(e, UIA_IsInvokePatternAvailablePropertyId));
        Self {
            role,
            editable,
            name: words(&e.CachedName().unwrap_or_default().to_string()),
            rect: rect(e.CachedBoundingRectangle().unwrap_or_default()),
            pid: e.CachedProcessId().unwrap_or_default() as u32,
            password: e.CachedIsPassword().is_ok_and(|b| b.as_bool()),
            element,
        }
    }
    pub unsafe fn help(&self) -> String {
        words(&self.element.CachedHelpText().unwrap_or_default().to_string())
    }
    /// Who made the control: "Win32", "XAML", "Chrome"...
    pub unsafe fn framework(&self) -> String {
        self.element.CurrentFrameworkId().unwrap_or_default().to_string()
    }
    pub unsafe fn class(&self) -> String {
        self.element.CachedClassName().unwrap_or_default().to_string()
    }
    /// What is written in it. Long documents stop after `most` letters.
    pub unsafe fn value(&self, most: i32) -> Option<String> {
        if self.password {
            return None;
        }
        if Self::flag(&self.element, UIA_IsValuePatternAvailablePropertyId) {
            return Some(Self::text(&self.element, UIA_ValueValuePropertyId)).map(|t| short(&t, most as usize));
        }
        let text = self.element.GetCachedPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?;
        text.DocumentRange().and_then(|r| r.GetText(most)).ok().map(|t| t.to_string())
    }
    unsafe fn selected(&self) -> Option<String> {
        let text = self.element.GetCachedPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?;
        let chosen = text.GetSelection().ok()?;
        let mut all = String::new();
        for i in 0..chosen.Length().ok()?.min(8) {
            all += &chosen.GetElement(i).and_then(|r| r.GetText(20_000)).ok()?.to_string();
        }
        Some(words(&all)).filter(|t| !t.trim().is_empty())
    }
}
/// Windows puts marks nobody sees around names that mix directions, and a stand-in for every picture.
fn words(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{fffc}' | '\0')).collect::<String>().trim().to_owned()
}
/// The rules that decide which controls matter read the Mac's names of roles. The second value: text goes in it.
#[allow(non_upper_case_globals)]
fn role(kind: UIA_CONTROLTYPE_ID, aria: &str, web: bool, writes: bool, reachable: bool, text: bool, invokes: bool) -> (&'static str, bool) {
    match kind {
        UIA_EditControlTypeId if web && !writes => ("AXStaticText", false),
        UIA_EditControlTypeId if aria.contains("search") => ("AXSearchField", true),
        UIA_EditControlTypeId => ("AXTextField", true),
        UIA_ComboBoxControlTypeId if writes => ("AXComboBox", true),
        UIA_ComboBoxControlTypeId => ("AXPopUpButton", false),
        // The page of a browser is a document. So is the sheet of Notepad, and that one is written in.
        UIA_DocumentControlTypeId if web => ("AXWebArea", false),
        UIA_DocumentControlTypeId if text && reachable => ("AXTextArea", true),
        UIA_DocumentControlTypeId => ("AXWebArea", false),
        UIA_GroupControlTypeId | UIA_CustomControlTypeId | UIA_TextControlTypeId if web && writes && reachable => ("AXTextArea", true),
        UIA_ButtonControlTypeId if aria == "switch" => ("AXSwitch", false),
        UIA_ButtonControlTypeId => ("AXButton", false),
        UIA_SplitButtonControlTypeId => ("AXMenuButton", false),
        UIA_HyperlinkControlTypeId => ("AXLink", false),
        UIA_CheckBoxControlTypeId => ("AXCheckBox", false),
        UIA_RadioButtonControlTypeId => ("AXRadioButton", false),
        UIA_MenuItemControlTypeId => ("AXMenuItem", false),
        UIA_TabItemControlTypeId => ("AXTab", false),
        UIA_SliderControlTypeId => ("AXSlider", false),
        UIA_SpinnerControlTypeId => ("AXIncrementor", false),
        UIA_ListItemControlTypeId | UIA_DataItemControlTypeId | UIA_TreeItemControlTypeId if web && !reachable && !invokes => ("AXGroup", false),
        UIA_ListItemControlTypeId => ("AXCell", false),
        UIA_DataItemControlTypeId | UIA_TreeItemControlTypeId => ("AXRow", false),
        UIA_TextControlTypeId => ("AXStaticText", false),
        UIA_ImageControlTypeId => ("AXImage", false),
        UIA_WindowControlTypeId => ("AXWindow", false),
        UIA_ToolBarControlTypeId => ("AXToolbar", false),
        UIA_TabControlTypeId => ("AXTabGroup", false),
        UIA_MenuBarControlTypeId => ("AXMenuBar", false),
        UIA_MenuControlTypeId => ("AXMenu", false),
        UIA_ScrollBarControlTypeId => ("AXScrollBar", false),
        UIA_TitleBarControlTypeId => ("AXTitleBar", false),
        _ => ("AXGroup", false),
    }
}
const CONTROLS: &[&str] = &[
    "AXButton", "AXCheckBox", "AXRadioButton", "AXLink", "AXMenuButton", "AXMenuItem", "AXPopUpButton", "AXTab",
    "AXIncrementor", "AXSwitch", "AXSlider", "AXCell", "AXRow", "AXComboBox", "AXTextField", "AXTextArea", "AXSearchField",
];

/// The address of the page in a browser window. The address bar may hold a draft, so it is never read.
pub(super) unsafe fn document(win: &WindowInfo) -> Result<String> {
    let eyes = Eyes::open()?;
    let address = eyes.address(win)?;
    ensure!(GetForegroundWindow() == hwnd(win) || active(win.pid) || foreground().is_ok_and(|now| same_window(&now, win)), "Focus changed");
    Ok(address)
}
impl Eyes {
    unsafe fn address(&self, win: &WindowInfo) -> Result<String> {
        let root = self.api.ElementFromHandle(hwnd(win))?;
        let is = self.api.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_DocumentControlTypeId.0))?;
        let shown = self.api.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))?;
        let (wanted, cache) = (self.api.CreateAndCondition(&is, &shown)?, self.cache()?);
        let of = |page: IUIAutomationElement| {
            let page = Seen::of(page);
            let address = page.value(8000).filter(|_| page.rect.contains(win.bounds.center()))?;
            (address.starts_with("https://") || address.starts_with("http://")).then_some(address)
        };
        // The first one is the page, unless the browser keeps panels of its own before it.
        let Ok(first) = root.FindFirstBuildCache(TreeScope_Descendants, &wanted, &cache) else { return Ok(String::new()) };
        if let Some(address) = of(first) {
            return Ok(address);
        }
        let all = root.FindAllBuildCache(TreeScope_Descendants, &wanted, &cache)?;
        Ok((1..all.Length()?.min(40)).filter_map(|i| all.GetElement(i).ok()).find_map(of).unwrap_or_default())
    }
}
/// A browser window that keeps no history says so in the name it gives to screen readers. A window never
/// changes side, so the answer is kept.
pub(super) fn is_private(w: &WindowInfo) -> bool {
    static ASKED: LazyLock<Mutex<HashMap<(u64, u32), bool>>> = LazyLock::new(Default::default);
    if private_window(w) {
        return true;
    }
    if !incognito_shield_enabled() || !crate::navigation::is_browser(&w.app) {
        return false;
    }
    if let Some(known) = ASKED.lock().unwrap_or_else(|e| e.into_inner()).get(&(w.id, w.pid)) {
        return *known;
    }
    let read = || -> Result<bool> {
        unsafe {
            let eyes = Eyes::open()?;
            let root = eyes.api.ElementFromHandle(hwnd(w))?;
            let named = |name: String| private_window(&WindowInfo { title: name, app: w.app.clone(), ..Default::default() });
            if named(words(&root.CurrentName()?.to_string())) {
                return Ok(true);
            }
            // The button with the face, next to the address.
            let button = eyes.api.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ButtonControlTypeId.0))?;
            let page = eyes.api.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ToolBarControlTypeId.0))?;
            let mut bar = None;
            for wait in [0, 60, 120, 200] {
                thread::sleep(Duration::from_millis(wait));
                bar = root.FindFirst(TreeScope_Descendants, &page).ok();
                if bar.is_some() {
                    break;
                }
            }
            let Some(bar) = bar else {
                // A site installed as an app has a page and no tools. With neither, the window is still being
                // built and has nothing to say yet: it is asked again the next time.
                let site = eyes.api.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_DocumentControlTypeId.0))?;
                root.FindFirst(TreeScope_Descendants, &site).context("The window is not ready")?;
                return Ok(false);
            };
            let found = bar.FindAllBuildCache(TreeScope_Descendants, &button, &eyes.cache()?)?;
            for i in 0..found.Length()?.min(40) {
                let b = Seen::of(found.GetElement(i)?);
                let only = Frame { window: w.clone(), targets: vec![Target { role: "AXButton".into(), label: b.name, ..Default::default() }], ..Default::default() };
                if private_frame(&only) {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    };
    match read() {
        Ok(answer) => {
            let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
            if asked.len() > 400 {
                asked.clear();
            }
            asked.insert((w.id, w.pid), answer);
            answer
        }
        // A browser that does not answer cannot say that its window is not private.
        Err(_) => true,
    }
}
/// Minimize, maximize and close in the corner of a window. "Close" on a page is another thing.
fn of_the_frame(t: &Seen, win: &Rect, scale: f64) -> bool {
    t.role == "AXButton"
        && t.rect.x > win.x + win.w - 190. * scale
        && t.rect.y < win.y + 12. * scale
        && t.rect.h < 60. * scale
        && ["minimize", "maximize", "restore", "restore down", "close", "riduci a icona", "ingrandisci", "ripristina", "ripristina giù", "riduci", "chiudi"].contains(&t.name.to_lowercase().as_str())
}

pub(super) unsafe fn scan(win: &WindowInfo) -> Result<Frame> {
    let now = Instant::now();
    let eyes = Eyes::open()?;
    let root = eyes.api.ElementFromHandle(hwnd(win))?;
    let shown = eyes.api.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))?;
    let wanted = eyes.api.CreateAndCondition(&eyes.api.ControlViewCondition()?, &shown)?;
    let cache = eyes.cache()?;
    let read = |f: &mut Frame| -> Result<()> {
        let elements = root.FindAllBuildCache(TreeScope_Descendants, &wanted, &cache)?;
        let n = elements.Length()?;
        let scale = screen_of(win.bounds).map_or(1., |(_, _, scale)| scale);
        for i in 0..n.min(6000) {
            let Ok(element) = elements.GetElement(i) else { continue };
            let e = Seen::of(element);
            if e.password {
                f.restricted = true;
                continue;
            }
            let Some(rect) = overlap(e.rect, win.bounds) else { continue };
            if f.document.is_none() && e.role == "AXWebArea" {
                f.document = Some(rect);
            }
            if e.editable {
                // Values are inspected locally for secrets and never enter the model index.
                if let Some(value) = e.value(1600).filter(|v| !v.is_empty()) {
                    f.field_values.push(value);
                }
            }
            if matches!(e.role, "AXWindow" | "AXWebArea" | "AXScrollBar" | "AXTitleBar") || of_the_frame(&e, &win.bounds, scale) {
                continue;
            }
            let mut label = e.name.clone();
            if label.is_empty() {
                label = e.help();
            }
            let enabled = e.element.CachedIsEnabled().is_ok_and(|b| b.as_bool());
            if CONTROLS.contains(&e.role) && enabled && (!label.is_empty() || e.editable) && f.targets.len() < MAX_TARGETS {
                f.targets.push(Target {
                    role: e.role.into(),
                    label: if label.is_empty() { "Text field".into() } else { short(&label, 420) },
                    rect,
                    editable: e.editable,
                    ..Default::default()
                });
            } else if !label.is_empty() && f.spans.len() < 800 && !matches!(e.role, "AXToolbar" | "AXMenuBar" | "AXMenu" | "AXTabGroup") {
                f.spans.push(Span { text: short(&label, 1600), rect });
            }
        }
        if n > 6000 || f.targets.len() >= MAX_TARGETS || f.spans.len() >= 800 {
            f.source.push_str(" (partial)");
        }
        Ok(())
    };
    // A browser builds the tree of its page only once somebody asks, and it takes a moment.
    let browser = crate::navigation::is_browser(&win.app);
    let mut waits = [60, 120, 200, 320].iter();
    loop {
        let mut f = Frame { window: win.clone(), source: "UI Automation".into(), ..Default::default() };
        read(&mut f)?;
        let empty = browser && !f.restricted && f.document.is_none_or(|page| !f.targets.iter().map(|t| t.rect).chain(f.spans.iter().map(|s| s.rect)).any(|r| page.contains(r.center())));
        match waits.next().filter(|_| empty) {
            Some(wait) => thread::sleep(Duration::from_millis(*wait)),
            None => {
                f.clocks.ax_scan = elapsed(now);
                return Ok(f);
            }
        }
    }
}
pub(super) fn overlap(a: Rect, b: Rect) -> Option<Rect> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let r = Rect { x, y, w: (a.x + a.w).min(b.x + b.w) - x, h: (a.y + a.h).min(b.y + b.h) - y };
    (a.valid() && r.valid()).then_some(r)
}

unsafe fn what_is_at(at: (f64, f64)) -> Option<Pointer> {
    let mut out = Pointer { x: at.0, y: at.1, ..Default::default() };
    if let Some((id, ..)) = screen_of(Rect { x: at.0, y: at.1, w: 1., h: 1. }) {
        out.display = id;
    }
    let eyes = Eyes::open().ok()?;
    let point = POINT { x: at.0.round() as i32, y: at.1.round() as i32 };
    let over = GetAncestor(WindowFromPoint(point), GA_ROOT);
    if !over.is_invalid() && apps::pid(over) != GetCurrentProcessId() {
        let w = WindowInfo { id: over.0 as usize as u64, pid: apps::pid(over), title: apps::title(over), app: apps::app_name(apps::pid(over)), ..Default::default() };
        if is_private(&w) {
            return None;
        }
        (out.app, out.window) = (w.app, w.title);
        let mut next = eyes.at(at.0, at.1).ok();
        for _ in 0..5 {
            let Some(e) = next.filter(|e| !e.password && !matches!(e.role, "AXWindow" | "AXWebArea") && e.pid != GetCurrentProcessId()) else { break };
            let mut name = e.name.clone();
            if name.is_empty() && matches!(e.role, "AXTextField" | "AXTextArea" | "AXComboBox" | "AXSearchField" | "AXCell" | "AXPopUpButton") {
                name = e.value(400).map(|v| words(&v)).unwrap_or_default();
            }
            if name.is_empty() {
                name = e.help();
            }
            if !name.is_empty() {
                (out.role, out.label, out.rect) = (e.role.into(), short(&name, 400), e.rect);
                break;
            }
            next = eyes.parent(&e);
        }
    }
    let front = GetAncestor(GetForegroundWindow(), GA_ROOT);
    if !front.is_invalid() && apps::pid(front) != GetCurrentProcessId() {
        let w = WindowInfo { id: front.0 as usize as u64, pid: apps::pid(front), title: apps::title(front), app: apps::app_name(apps::pid(front)), ..Default::default() };
        let hidden = is_private(&w);
        (out.front, out.front_window) = (w.app, w.title);
        if !hidden {
            out.selected = eyes.focused().ok().filter(|e| !e.password).and_then(|e| e.selected()).unwrap_or_default();
        }
    }
    Some(out)
}
/// None when the pointer is over a private window.
pub fn pointer() -> Option<Pointer> {
    let mut at = POINT::default();
    unsafe {
        GetCursorPos(&mut at).ok()?;
        what_is_at((at.x as f64, at.y as f64))
    }
}
/// What is drawn at a point of the screen, whoever it belongs to.
pub fn at(x: f64, y: f64) -> Option<Pointer> {
    unsafe { what_is_at((x, y)) }
}
/// `false` only when something else is drawn where this control should be.
pub fn uncovered(_pid: u32, wanted: &Rect) -> bool {
    let look = || -> Result<bool> {
        unsafe {
            let eyes = Eyes::open()?;
            let (x, y) = wanted.center();
            let mut next = Some(eyes.at(x, y)?);
            for i in 0..9 {
                let Some(e) = next else { break };
                // Between two lines of a title there is only the box that holds it.
                let r = Rect { x: e.rect.x - 5., y: e.rect.y - 5., w: e.rect.w + 10., h: e.rect.h + 10. };
                let inside = wanted.x >= r.x && wanted.y >= r.y && wanted.x + wanted.w <= r.x + r.w && wanted.y + wanted.h <= r.y + r.h;
                if inside && (i == 0 || e.role == "AXLink") {
                    return Ok(true);
                }
                next = eyes.parent(&e);
            }
            Ok(false)
        }
    };
    look().unwrap_or(true)
}

/// The display a rectangle is on: its number, its place and its scale.
pub(super) fn screen_of(r: Rect) -> Option<(u32, Rect, f64)> {
    let (x, y) = r.center();
    unsafe {
        let m = MonitorFromPoint(POINT { x: x as i32, y: y as i32 }, MONITOR_DEFAULTTONULL);
        let (place, _) = monitor(m)?;
        let (mut dx, mut dy) = (96, 96);
        let _ = ::windows::Win32::UI::HiDpi::GetDpiForMonitor(m, ::windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        Some((m.0 as usize as u32, place, dx as f64 / 96.))
    }
}
/// The whole display and the part of it that the taskbar leaves free.
pub(super) unsafe fn monitor(m: HMONITOR) -> Option<(Rect, Rect)> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    (!m.is_invalid() && GetMonitorInfoW(m, &mut info).as_bool()).then(|| (rect(info.rcMonitor), rect(info.rcWork)))
}
pub(super) unsafe fn monitors() -> Vec<HMONITOR> {
    unsafe extern "system" fn keep(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> ::windows::core::BOOL {
        (*(data.0 as *mut Vec<HMONITOR>)).push(m);
        true.into()
    }
    let mut found: Vec<HMONITOR> = Vec::new();
    let _ = EnumDisplayMonitors(None, None, Some(keep), LPARAM(&mut found as *mut Vec<HMONITOR> as isize));
    found
}
/// The pixels of a part of the screen, blue first, made to fit in `w` by `h`.
unsafe fn copy(from: Rect, w: i32, h: i32, pointer: bool) -> Result<Vec<u8>> {
    ensure!(from.valid() && w > 0 && h > 0 && w <= 16384 && h <= 16384, "Nothing to capture");
    let screen = GetDC(None);
    ensure!(!screen.is_invalid(), "Screen capture unavailable");
    let memory = CreateCompatibleDC(Some(screen));
    let header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let bitmap = CreateDIBSection(Some(screen), &header, DIB_RGB_COLORS, &mut bits, None, 0);
    let taken = bitmap.map_err(anyhow::Error::from).and_then(|bitmap| {
        let before = SelectObject(memory, bitmap.into());
        SetStretchBltMode(memory, HALFTONE);
        let _ = SetBrushOrgEx(memory, 0, 0, None);
        let (fx, fy, fw, fh) = (from.x.round() as i32, from.y.round() as i32, from.w.round() as i32, from.h.round() as i32);
        let drawn = if (fw, fh) == (w, h) {
            BitBlt(memory, 0, 0, w, h, Some(screen), fx, fy, SRCCOPY | CAPTUREBLT).is_ok()
        } else {
            StretchBlt(memory, 0, 0, w, h, Some(screen), fx, fy, fw, fh, SRCCOPY | CAPTUREBLT).as_bool()
        };
        if pointer && drawn {
            draw_pointer(memory, from, w as f64 / from.w);
        }
        let _ = GdiFlush();
        let pixels = drawn.then(|| std::slice::from_raw_parts(bits.cast::<u8>(), w as usize * h as usize * 4).to_vec());
        SelectObject(memory, before);
        let _ = DeleteObject(bitmap.into());
        pixels.context("Screen capture unavailable")
    });
    let _ = DeleteDC(memory);
    ReleaseDC(None, screen);
    taken
}
unsafe fn draw_pointer(on: HDC, from: Rect, scale: f64) {
    let mut now = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    if GetCursorInfo(&mut now).is_err() || now.flags != CURSOR_SHOWING {
        return;
    }
    let mut icon = ICONINFO::default();
    if GetIconInfo(now.hCursor.into(), &mut icon).is_err() {
        return;
    }
    let size = GetSystemMetrics(SM_CXCURSOR) as f64 * scale;
    let place = |at: i32, hot: u32, start: f64| ((at as f64 - hot as f64 - start) * scale).round() as i32;
    let _ = DrawIconEx(on, place(now.ptScreenPos.x, icon.xHotspot, from.x), place(now.ptScreenPos.y, icon.yHotspot, from.y), now.hCursor.into(), size as i32, size as i32, 0, None, DI_NORMAL);
    for part in [icon.hbmColor, icon.hbmMask] {
        if !part.is_invalid() {
            let _ = DeleteObject(part.into());
        }
    }
}
/// The pixels of one window. What lies over it is painted over, because it belongs to somebody else, and
/// a window that hides too much of it leaves nothing to look at.
pub(super) unsafe fn picture(win: &WindowInfo) -> Result<(Vec<u8>, i32, i32)> {
    let process = apps::raw_pid(hwnd(win));
    let mut above = Vec::new();
    for w in apps::every() {
        if w == hwnd(win) {
            break;
        }
        // Our own windows never show in a capture, and a menu belongs to the window it opens from.
        let whose = apps::raw_pid(w);
        if whose == GetCurrentProcessId() || GetWindow(w, GW_OWNER) == Ok(hwnd(win)) || (whose == process && !apps::belongs_to_an_app(w)) {
            continue;
        }
        if let Some(other) = apps::frame_rect(w).map(rect) {
            if covers(other, win.bounds, IsWindowVisible(w).as_bool() && !IsIconic(w).as_bool(), apps::cloaked(w), click_through(w)) {
                above.push(other);
            }
        }
    }
    let (_, screen, _) = screen_of(win.bounds).context("Display unavailable")?;
    let (left, top, w, h) = capture_crop(win.bounds, screen).context("Keep the target window on one display")?;
    let part = Rect { x: screen.x + left as f64, y: screen.y + top as f64, w: w as f64, h: h as f64 };
    let mut pixels = copy(part, w, h, false)?;
    let mut covered = vec![false; w as usize * h as usize];
    for other in above {
        mark(&mut covered, (w, h), part, 1., other, true);
    }
    ensure!(covered.iter().filter(|c| **c).count() * 5 <= covered.len() * 2, "Move covering windows away before screen capture");
    paint(&mut pixels, &covered);
    Ok((pixels, w, h))
}
/// Every display, with the windows on it when they are wanted.
pub(super) fn displays(list_windows: bool) -> Vec<Display> {
    let windows = if list_windows { apps::all_windows() } else { Vec::new() };
    let shown = unsafe { monitors() }.into_iter().filter_map(|m| unsafe { monitor(m) }.map(|(place, _)| (m.0 as usize as u32, place)));
    // The corner of the main display is where Windows starts to count.
    shown.enumerate().map(|(n, (id, place))| Display {
        id,
        name: format!("Display {}", n + 1),
        primary: place.x == 0. && place.y == 0.,
        widget: false,
        windows: windows.iter().filter(|w| screen_of(w.bounds).is_some_and(|(on, ..)| on == id)).cloned().collect(),
    }).collect()
}
/// A picture of a display, or of the part of it around `part`, as base64 JPEG. Private windows are
/// left out, whether they are in front or not.
pub fn snapshot(display: u32, part: Option<Rect>, side: f64, windows: &[WindowInfo], pointer: bool) -> Option<String> {
    unsafe {
        let screen = monitors().into_iter().find(|m| m.0 as usize as u32 == display).or_else(|| monitors().into_iter().next())?;
        let (whole, _) = monitor(screen)?;
        let part = match part.filter(|p| p.valid()) {
            Some(part) => overlap(part, whole)?,
            None => whole,
        };
        let scale = (side / part.w.max(part.h)).min(1.);
        let (w, h) = ((part.w * scale).round().max(1.) as i32, (part.h * scale).round().max(1.) as i32);
        let mut pixels = copy(part, w, h, pointer).ok()?;
        // The list begins with the window in use, even when another one is kept on top of it.
        let order = apps::every();
        let mut windows = windows.to_vec();
        windows.sort_by_key(|win| order.iter().position(|w| *w == hwnd(win)));
        hide(&mut pixels, (w, h), part, scale, &windows);
        jpeg(&pixels, w, h, side.max(1.) as u32, 62).ok()
    }
}
/// Paints over what shows of a private window.
fn hide(pixels: &mut [u8], (w, h): (i32, i32), part: Rect, scale: f64, windows: &[WindowInfo]) {
    let private: Vec<bool> = windows.iter().map(is_private).collect();
    if !private.contains(&true) {
        return;
    }
    let mut covered = vec![false; w as usize * h as usize];
    // From the one at the bottom, so that what lies above shows again.
    for (win, private) in windows.iter().zip(private).rev() {
        mark(&mut covered, (w, h), part, scale, win.bounds, private);
    }
    paint(pixels, &covered);
}
/// Says of every pixel of a picture that lies in `place` whether it has to go.
fn mark(covered: &mut [bool], (w, h): (i32, i32), part: Rect, scale: f64, place: Rect, goes: bool) {
    let Some(r) = overlap(place, part) else { return };
    let along = |from: f64, to: f64, most: i32| ((from * scale).floor().max(0.) as usize, ((to * scale).ceil() as usize).min(most as usize));
    let ((x1, x2), (y1, y2)) = (along(r.x - part.x, r.x + r.w - part.x, w), along(r.y - part.y, r.y + r.h - part.y, h));
    for y in y1..y2 {
        covered[y * w as usize + x1..y * w as usize + x2].fill(goes);
    }
}
fn paint(pixels: &mut [u8], covered: &[bool]) {
    for (at, _) in covered.iter().enumerate().filter(|(_, c)| **c) {
        pixels[at * 4..at * 4 + 3].fill(0x60);
    }
}
pub(super) fn jpeg(bytes: &[u8], w: i32, h: i32, side: u32, quality: u8) -> Result<String> {
    let rgb = RgbImage::from_raw(w as u32, h as u32, bytes.as_chunks::<4>().0.iter().flat_map(|b| [b[2], b[1], b[0]]).collect()).context("Invalid picture")?;
    let whole = image::DynamicImage::ImageRgb8(rgb);
    let small = if w.max(h) as u32 > side { whole.thumbnail(side, side) } else { whole };
    let mut buf = Vec::new();
    JpegEncoder::new_with_quality(&mut buf, quality).encode_image(&small)?;
    Ok(STANDARD.encode(buf))
}
pub(super) fn ocr(f: &mut Frame, bytes: &[u8], w: i32, h: i32) -> Result<()> {
    let _com = unsafe { Apartment::open()? };
    let writer = DataWriter::new()?;
    writer.WriteBytes(bytes)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, w, h)?;
    let result = OcrEngine::TryCreateFromUserProfileLanguages()?.RecognizeAsync(&bitmap)?.join()?;
    for line in result.Lines()? {
        let (mut x, mut y, mut right, mut bottom) = (f64::MAX, f64::MAX, 0_f64, 0_f64);
        for word in line.Words()? {
            let r = word.BoundingRect()?;
            x = x.min(r.X as f64);
            y = y.min(r.Y as f64);
            right = right.max((r.X + r.Width) as f64);
            bottom = bottom.max((r.Y + r.Height) as f64);
        }
        let rect = Rect { x: f.window.bounds.x + x, y: f.window.bounds.y + y, w: right - x, h: bottom - y };
        add_word(f, Target { role: "ocr".into(), rect, label: line.Text()?.to_string(), ..Default::default() });
    }
    f.source.push_str(" + OCR");
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_sheet_of_notepad_is_written_in_and_a_page_is_not() {
        assert_eq!(role(UIA_DocumentControlTypeId, "", false, false, true, true, false), ("AXTextArea", true));
        assert_eq!(role(UIA_DocumentControlTypeId, "", true, false, true, true, false), ("AXWebArea", false));
        assert_eq!(role(UIA_EditControlTypeId, "searchbox", true, true, true, true, false), ("AXSearchField", true));
        assert_eq!(role(UIA_GroupControlTypeId, "", true, true, true, true, false), ("AXTextArea", true));
        assert_eq!(role(UIA_ListItemControlTypeId, "", true, false, false, false, false).0, "AXGroup", "a line of a list on a page");
        assert_eq!(words("\u{200e}Nome\u{fffc} "), "Nome");
    }
    #[test]
    fn only_what_shows_of_a_private_window_is_painted_over() {
        let r = |x, y, w, h| Rect { x, y, w, h };
        let win = |title: &str, bounds| WindowInfo { title: title.into(), app: "Google Chrome".into(), bounds, ..Default::default() };
        crate::guard::set_incognito_shield(true);
        let mut pixels = vec![255u8; 10 * 10 * 4];
        let windows = [win("Sopra", r(100., 100., 5., 10.)), win("Incognito", r(100., 100., 10., 5.))];
        // The one above is a browser that cannot be asked here: it counts as private too, so only the rest matters.
        hide(&mut pixels, (10, 10), r(100., 100., 10., 10.), 1., &windows);
        assert_eq!(pixels[9 * 4], 0x60);
        assert_eq!(pixels[(9 * 10 + 9) * 4], 255);
    }
}
