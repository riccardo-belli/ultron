use crate::{guard::Interlock, model::*};
use anyhow::{ensure, Result};
use std::sync::Arc;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
pub(crate) mod windows;
#[cfg(target_os = "macos")]
pub(crate) use macos::region;
#[cfg(target_os = "macos")]
pub use macos::{active, all_windows, at, click_at, close_window, draw, end_loans, expect_moves, focused_holds, full_screen_elsewhere, give_focus, hands_off, hover, in_field, lend_clipboard, paste, pointer, press, raise_window, responds, snapshot, system_asks, trash, uncovered, writes, Loan, Native};
#[cfg(windows)]
pub(crate) use windows::region;
#[cfg(windows)]
pub use windows::{active, all_windows, at, click_at, close_window, draw, end_loans, expect_moves, focused_holds, full_screen_elsewhere, give_focus, hands_off, hover, in_field, lend_clipboard, letting, paste, pointer, press, raise_window, responds, snapshot, system_asks, track_overlay, track_widget, trash, uncovered, writes, Loan, Native, TAG};
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) mod unsupported;
#[cfg(not(any(windows, target_os = "macos")))]
pub use unsupported::Native;
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn region() -> String {
    String::new()
}

/// Where the pointer is and what the user is pointing at.
#[derive(serde::Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Pointer {
    pub x: f64,
    pub y: f64,
    pub display: u32,
    pub app: String,
    pub window: String,
    pub role: String,
    pub label: String,
    pub rect: Rect,
    /// The app in front and its window, where the selection is. The pointer may be over another one.
    pub front: String,
    pub front_window: String,
    /// The text selected in the front app. Empty for a private window.
    pub selected: String,
}
/// A key of an app's own shortcuts, or a few letters typed one at a time. The codes are those of a Mac keyboard.
#[derive(Debug, Clone, PartialEq)]
pub enum Press {
    Key { code: i32, flags: u64 },
    Text(String),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pasted {
    /// The field shows the text.
    Seen,
    /// Sent to a field that cannot be read back.
    Sent,
    WindowChanged,
    NoField,
    Terminal,
}

/// What this build can do on this operating system. The interface, error
/// text, `doctor` and the documentation's status matrix all read this one
/// table, so a feature is never offered where no adapter exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Capabilities {
    pub platform: &'static str,
    /// Read another application's controls and send it clicks and keys.
    pub desktop_control: bool,
    /// Pause on physical input and stop on a double Escape.
    pub takeover_monitor: bool,
    pub screen_capture: bool,
    /// Open and close groups of browser tabs with verified identities.
    pub tab_batches: bool,
    pub displays: bool,
    pub window_actions: bool,
    pub system_commands: bool,
    pub grok_composer: bool,
    pub credential_store: bool,
    pub global_shortcut: bool,
    pub content_protection: bool,
}

impl Capabilities {
    /// Every capability on. For test and example drivers, whose behavior
    /// must not depend on the machine the tests happen to run on.
    pub const fn everything() -> Self {
        Self {
            platform: "fixture",
            desktop_control: true,
            takeover_monitor: true,
            screen_capture: true,
            tab_batches: true,
            displays: true,
            window_actions: true,
            system_commands: true,
            grok_composer: true,
            credential_store: true,
            global_shortcut: true,
            content_protection: true,
        }
    }
}

pub fn capabilities() -> Capabilities {
    #[cfg(target_os = "macos")]
    {
        Capabilities {
            platform: "macos",
            desktop_control: true,
            takeover_monitor: true,
            screen_capture: true,
            tab_batches: true,
            displays: true,
            window_actions: true,
            system_commands: true,
            grok_composer: true,
            credential_store: true,
            global_shortcut: true,
            content_protection: true,
        }
    }
    #[cfg(windows)]
    {
        Capabilities {
            platform: "windows",
            desktop_control: true,
            takeover_monitor: true,
            screen_capture: true,
            tab_batches: false,
            displays: false,
            window_actions: true,
            system_commands: true,
            grok_composer: false,
            credential_store: true,
            global_shortcut: true,
            content_protection: true,
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Capabilities {
            platform: "linux",
            desktop_control: false,
            takeover_monitor: false,
            screen_capture: false,
            tab_batches: false,
            displays: false,
            window_actions: false,
            system_commands: false,
            grok_composer: false,
            credential_store: false,
            // Wayland compositors do not let an application register one.
            global_shortcut: std::env::var_os("WAYLAND_DISPLAY").is_none(),
            content_protection: false,
        }
    }
}

/// A local check of the foreground application and its current document.
/// Never serialize a document address into a prompt, journal, or client reply.
#[derive(Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct LaunchInfo {
    pub app: String,
    pub pid: u32,
    pub title: String,
    pub document: String,
    pub window: u32,
}

/// Browser chrome and links from the selected page. Keep this data local.
#[derive(Default, serde::Deserialize)]
pub struct BrowserPage {
    pub window: WindowInfo,
    pub document: String,
    pub tabs: usize,
    #[serde(default)]
    pub tab_ids: Vec<u64>,
    pub links: Option<Vec<BrowserLink>>,
    pub restricted: bool,
}

#[derive(Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct BrowserLink {
    pub url: String,
    pub label: String,
    pub article: usize,
    pub heading: bool,
    pub top_headline: bool,
    pub navigation: bool,
    pub pinned: bool,
}

impl BrowserPage {
    pub fn has_tab_ids(&self) -> bool {
        self.tabs > 0 && self.tab_ids.len() == self.tabs
    }

    pub fn same_window(&self, other: &Self) -> bool {
        self.window.pid == other.window.pid && self.window.id == other.window.id
    }
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct Display {
    pub id: u32,
    pub name: String,
    pub primary: bool,
    pub widget: bool,
    pub windows: Vec<WindowInfo>,
}

/// Two observations of one window. Titles and bounds change while a page
/// loads or a window animates, so identity is the handle and its process.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn same_window(a: &WindowInfo, b: &WindowInfo) -> bool {
    a.id == b.id && a.pid == b.pid
}

/// The part of a display to copy for a window, relative to that display.
/// A maximized or snapped window may overhang its display by a few pixels of
/// invisible frame, so a small overhang is clamped instead of refused.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn capture_crop(window: Rect, screen: Rect) -> Option<(i32, i32, i32, i32)> {
    const SLACK: f64 = 12.;
    if !window.valid() || !screen.valid() || !screen.contains(window.center()) {
        return None;
    }
    let left = window.x.max(screen.x);
    let top = window.y.max(screen.y);
    let right = (window.x + window.w).min(screen.x + screen.w);
    let bottom = (window.y + window.h).min(screen.y + screen.h);
    let trimmed = [
        left - window.x,
        top - window.y,
        window.x + window.w - right,
        window.y + window.h - bottom,
    ];
    if trimmed.iter().any(|edge| *edge > SLACK) || right - left < 1. || bottom - top < 1. {
        return None;
    }
    Some((
        (left - screen.x) as i32,
        (top - screen.y) as i32,
        (right - left) as i32,
        (bottom - top) as i32,
    ))
}

/// Whether another top-level window really hides part of the target. Hidden,
/// cloaked and click-through windows are in the window list but cover nothing.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn covers(
    other: Rect,
    target: Rect,
    visible: bool,
    cloaked: bool,
    click_through: bool,
) -> bool {
    visible
        && !cloaked
        && !click_through
        && other.w >= 1.
        && other.h >= 1.
        && other.x < target.x + target.w
        && other.x + other.w > target.x
        && other.y < target.y + target.h
        && other.y + other.h > target.y
}

pub trait DesktopDriver: Send + Sync + 'static {
    /// What this driver can do. Test drivers override it to model another host.
    fn supports(&self) -> Capabilities {
        capabilities()
    }
    fn release_capture(&self) {}
    fn permissions(&self) -> Permissions;
    fn drive_ready(&self) -> bool {
        let p = self.permissions();
        p.monitor && p.accessibility
    }
    fn require_control(&self) -> Result<()> {
        ensure!(
            self.drive_ready(),
            "{}",
            self.permissions().control_issue_on(&self.supports())
        );
        Ok(())
    }
    fn permissions_page(&self, kind: &str) -> Result<()>;
    fn observe(&self, pixels: bool) -> Result<Frame>;
    fn displays(&self, _list_windows: bool) -> Result<Vec<Display>> {
        anyhow::bail!("Display targeting is available on macOS")
    }
    fn observe_display(&self, _display: u32, _pixels: bool) -> Result<Frame> {
        anyhow::bail!("Display targeting is available on macOS")
    }
    fn place_launch(&self, _display: u32, _info: &LaunchInfo) -> Result<()> {
        anyhow::bail!("Window placement is available on macOS")
    }
    fn open_url_window(&self, _url: &str, _browser: &str) -> Result<()> {
        anyhow::bail!("Opening a browser window on a specific display is unavailable")
    }
    fn monitor(&self, lock: Arc<Interlock>) -> Result<()>;
    fn dispatch(
        &self,
        window: &WindowInfo,
        action: &Action,
        lock: &Interlock,
        ticket: u64,
    ) -> Result<()>;
    fn focus(&self, _: &WindowInfo) -> Result<()> {
        Ok(())
    }
    /// Whether the keyboard writes in the text field at this point.
    fn text_focused(&self, _window: &WindowInfo, _at: (f64, f64)) -> bool {
        false
    }
    fn open_url(&self, _url: &str) -> Result<()> {
        anyhow::bail!("Opening URLs is unavailable on this driver")
    }
    fn open_url_in(&self, url: &str, browser: Option<&str>) -> Result<()> {
        ensure!(browser.is_none(), "The chosen browser is unavailable");
        self.open_url(url)
    }
    fn browser_page(&self, _read_links: bool) -> Result<Option<BrowserPage>> {
        Ok(None)
    }
    fn browser_page_on(&self, _display: u32) -> Result<Option<BrowserPage>> {
        Ok(None)
    }
    fn browser_tab_ids(&self, window: &WindowInfo) -> Result<Vec<u64>> {
        let page = self
            .browser_page(false)?
            .filter(|page| page.window.pid == window.pid && page.window.id == window.id)
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "Bring the browser window where Hover opened those tabs to the front."
                )
            })?;
        ensure!(
            page.has_tab_ids(),
            "Hover couldn’t verify the browser tab identities"
        );
        Ok(page.tab_ids)
    }
    fn open_browser_tab(
        &self,
        _expected: &BrowserPage,
        _url: &str,
        _pin_document: bool,
        _lock: &Interlock,
        _ticket: u64,
    ) -> Result<()> {
        anyhow::bail!("Opening a verified browser tab is unavailable")
    }
    fn close_browser_tab(
        &self,
        _window: &WindowInfo,
        _tab: u64,
        _lock: &Interlock,
        _ticket: u64,
    ) -> Result<()> {
        anyhow::bail!("Closing an identified browser tab is unavailable")
    }
    fn open_browser_window(
        &self,
        _expected: &BrowserPage,
        _url: &str,
        _pin_document: bool,
        _lock: &Interlock,
        _ticket: u64,
    ) -> Result<()> {
        anyhow::bail!("Opening a separate browser window is unavailable")
    }
    /// Read-only browser research. No synthetic input to a background window.
    fn post_info(&self, pid: u32) -> Result<LaunchInfo> {
        self.launch_info(Some(pid))
    }
    /// A selected post may have a URL before its accessibility tree is ready.
    fn post_frame(&self, pid: u32, _url: &str) -> Result<Option<Frame>> {
        let frame = self.observe(false)?;
        ensure!(frame.window.pid == pid, "Browser changed");
        Ok(Some(frame))
    }
    fn open_post(&self, url: &str, browser: Option<&str>) -> Result<()> {
        self.open_url_in(url, browser)
    }
    fn launch_info(&self, _expected_browser: Option<u32>) -> Result<LaunchInfo> {
        Ok(LaunchInfo::default())
    }
    fn launch_info_auto(&self) -> Result<LaunchInfo> {
        self.launch_info(None)
    }
    fn open_app(&self, _app: &str) -> Result<()> {
        anyhow::bail!("Opening applications is unavailable on this driver")
    }
    fn system_command(&self, _cmd: &str) -> Result<Option<String>> {
        Ok(None)
    }
    fn window_action(&self, _action: &str, _display: Option<u32>) -> Result<String> {
        anyhow::bail!("Window management is available on macOS")
    }
    fn hide_app(&self, _app: &str) -> Result<bool> {
        Ok(false)
    }
}
pub fn validate(f: &Frame, action: &Action, lock: &Interlock, ticket: u64) -> Result<()> {
    ensure!(lock.live(ticket), "Stopped or paused");
    ensure!(
        !f.restricted && !action.target.protected,
        "Protected surface"
    );
    if matches!(
        action.gesture,
        Gesture::OpenUrl { .. } | Gesture::OpenApp { .. }
    ) {
        return Ok(());
    }
    ensure!(
        f.window.bounds.contains(action.target.rect.center()),
        "Control outside the active window"
    );
    if let Gesture::Drag { to } = action.gesture {
        ensure!(
            f.window.bounds.contains(to.center()),
            "Drop outside the active window"
        );
    }
    Ok(())
}
/// A browser toolbar is not evidence of an accessible document underneath it.
pub fn needs_ocr(f: &Frame) -> bool {
    if f.restricted {
        return false;
    }
    let top = f.window.bounds.y + (f.window.bounds.h * 0.23).min(154.);
    f.source.contains("(partial)")
        || !f
            .targets
            .iter()
            .any(|e| !e.editable && e.rect.center().1 > top && e.rect.w < 0.96 * f.window.bounds.w)
}
pub fn add_word(f: &mut Frame, word: Target) {
    if !word.rect.valid()
        || f.targets
            .iter()
            .any(|t| t.role != "ocr" && t.rect.contains(word.rect.center()))
    {
        return;
    }
    f.spans.push(Span {
        text: word.label.clone(),
        rect: word.rect,
    });
    f.targets.push(word);
}
pub fn annotate(frame: &mut Frame) {
    if frame.spans.is_empty() || frame.targets.is_empty() {
        return;
    }
    // Pre-index valid non-empty spans sorted by vertical center so each target
    // only inspects spans inside [y - 210, y + 20] via binary search: O((T+S) log S).
    let mut indexed: Vec<(f64, f64, usize)> = frame
        .spans
        .iter()
        .enumerate()
        .filter_map(|(idx, s)| {
            if !s.rect.valid() || s.text.trim().is_empty() {
                return None;
            }
            let (cx, cy) = s.rect.center();
            Some((cy, cx, idx))
        })
        .collect();
    indexed.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut nearby: Vec<(u32, usize)> = Vec::with_capacity(16);
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::with_capacity(8);
    let mut joined = String::with_capacity(128);

    for target in &mut frame.targets {
        if !target.context.is_empty() {
            continue;
        }
        let (x, y) = target.rect.center();
        // An unrelated navigation action can sit just above the first row of
        // content. This limits spatial associations only. Every original span
        // remains available to the local injection scan and the decision model.
        let inside = frame.document.filter(|r| r.contains((x, y)));
        let lo = indexed.partition_point(|&(cy, _, _)| cy < y - 210.0);
        nearby.clear();
        for &(cy, cx, idx) in &indexed[lo..] {
            if cy >= y + 20.0 {
                break;
            }
            if (cx - x).abs() >= 220.0 {
                continue;
            }
            let s = &frame.spans[idx];
            if s.text == target.label {
                continue;
            }
            if inside.is_some_and(|doc| !doc.contains((cx, cy))) {
                continue;
            }
            let dist = ((cx - x).abs() * 0.7 + (y - cy).abs()) as u32;
            nearby.push((dist, idx));
        }
        if nearby.is_empty() {
            continue;
        }
        nearby.sort_unstable_by_key(|&(d, _)| d);
        seen.clear();
        joined.clear();
        let mut taken = 0usize;
        for &(_, idx) in &nearby {
            let label = frame.spans[idx].text.as_str();
            if seen.insert(label) {
                if !joined.is_empty() {
                    joined.push(' ');
                }
                joined.push_str(label);
                taken += 1;
                if taken >= 4 {
                    break;
                }
            }
        }
        target.context = short(&joined, 360);
    }
}
/// The blank sheet in a window's picture, as a share of the window from 0 to 100. A drawing app gives it
/// no name, and a model reads its edges only roughly. The second value tells that something is drawn on it:
/// the white around the drawing still shows how far the sheet goes.
pub fn sheet(jpeg: &str) -> Option<(Rect, bool)> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(jpeg).ok()?;
    let picture = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).ok()?.to_luma8();
    let (w, h) = picture.dimensions();
    if w < 80 || h < 80 {
        return None;
    }
    let (columns, rows) = (160usize, 120usize);
    // Every pixel counts: a thin line parts two white areas.
    let mut blank = vec![true; columns * rows];
    let mut brightest = vec![0u8; columns * rows];
    for (x, y, p) in picture.enumerate_pixels() {
        let at = (y as usize * rows / h as usize) * columns + x as usize * columns / w as usize;
        brightest[at] = brightest[at].max(p[0]);
        if p[0] < 244 {
            blank[at] = false;
        }
    }
    // The largest rectangle under a row of bars, one row at a time.
    let (mut bars, mut best) = (vec![0usize; columns], (0usize, 0, 0, 0, 0));
    for r in 0..rows {
        for (c, bar) in bars.iter_mut().enumerate() {
            *bar = if blank[r * columns + c] { *bar + 1 } else { 0 };
        }
        let mut open: Vec<usize> = Vec::new();
        for c in 0..=columns {
            let height = bars.get(c).copied().unwrap_or(0);
            while let Some(&top) = open.last() {
                if bars[top] <= height && c < columns {
                    break;
                }
                open.pop();
                let left = open.last().map_or(0, |l| l + 1);
                let area = bars[top] * (c - left);
                if area > best.0 {
                    best = (area, left, r + 1 - bars[top], c, r + 1);
                }
            }
            open.push(c);
        }
    }
    let (area, mut left, mut top, mut right, mut bottom) = best;
    // A drawing leaves only pieces of a small sheet. What counts is the whole of it, further down.
    if area * 100 < columns * rows * 3 {
        return None;
    }
    // The tools above a sheet can be a white of their own, a shade darker, and touch it.
    let paper = brightest[(top + bottom) / 2 * columns + (left + right) / 2].saturating_sub(4);
    for (blank, bright) in blank.iter_mut().zip(&brightest) {
        *blank &= *bright >= paper;
    }
    // A drawing parts the white of the sheet. The piece around it reaches the edges of the sheet, and what
    // lies between is a few thin lines. A white window around a grey desk has much more in between.
    let white = blank.clone();
    let mut used = false;
    for start in 0..blank.len() {
        if !std::mem::take(&mut blank[start]) {
            continue;
        }
        let (mut l, mut t, mut e, mut b) = (columns, rows, 0, 0);
        let mut next = vec![start];
        while let Some(at) = next.pop() {
            let (c, r) = (at % columns, at / columns);
            (l, t, e, b) = (l.min(c), t.min(r), e.max(c + 1), b.max(r + 1));
            for (near, inside) in [(at.wrapping_sub(1), c > 0), (at + 1, c + 1 < columns), (at.wrapping_sub(columns), r > 0), (at + columns, r + 1 < rows)] {
                if inside && std::mem::take(&mut blank[near]) {
                    next.push(near);
                }
            }
        }
        let size = (e - l) * (b - t);
        // A strip of white next to the sheet is not a drawing.
        if l > best.1 || t > best.2 || e < best.3 || b < best.4 || size * 4 <= area * 5 || size <= (right - left) * (bottom - top) {
            continue;
        }
        let lines = (t..b).flat_map(|r| (l..e).map(move |c| r * columns + c)).filter(|&at| !white[at]).count();
        if lines * 4 <= size {
            // Paint draws its own pointer on the sheet: a mark of a few cells is not a drawing.
            (left, top, right, bottom, used) = (l, t, e, b, lines > 12);
        }
    }
    if (right - left) * (bottom - top) * 100 < columns * rows * 12 {
        return None;
    }
    let (sx, sy) = (100. / columns as f64, 100. / rows as f64);
    Some((Rect { x: left as f64 * sx, y: top as f64 * sy, w: (right - left) as f64 * sx, h: (bottom - top) as f64 * sy }, used))
}
pub fn grid(f: &mut Frame) {
    if !f.targets.is_empty() || f.jpeg.is_empty() {
        return;
    }
    let b = f.window.bounds;
    for i in 0..60 {
        let x = i % 10;
        let y = i / 10;
        f.targets.push(Target {
            label: format!("Row {} column {}", y + 1, x + 1),
            role: "grid".into(),
            rect: Rect {
                x: b.x + x as f64 * b.w / 10.,
                y: b.y + y as f64 * b.h / 6.,
                w: b.w / 10.,
                h: b.h / 6.,
            },
            ..Default::default()
        });
    }
    f.source.push_str(" + grid");
}

#[cfg(test)]
mod window_rules {
    use super::*;
    fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }
    #[test]
    fn the_blank_sheet_is_measured() {
        use base64::Engine;
        let picture = |sheet: Option<(u32, u32, u32, u32)>, line: bool, house: bool| {
            let img = image::RgbImage::from_fn(1000, 720, |x, y| {
                let on = sheet.is_some_and(|(a, b, c, d)| x >= a && x < c && y >= b && y < d);
                let wall = house && (200..700).contains(&x) && (200..600).contains(&y) && !((206..694).contains(&x) && (206..594).contains(&y));
                if on && !wall && !(line && x.abs_diff(300) < 3) { image::Rgb([255, 255, 255]) } else { image::Rgb([206, 206, 206]) }
            });
            let mut bytes = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgb8(img).write_to(&mut bytes, image::ImageFormat::Jpeg).unwrap();
            base64::engine::general_purpose::STANDARD.encode(bytes.into_inner())
        };
        for house in [false, true] {
            let (s, used) = sheet(&picture(Some((60, 80, 860, 650)), false, house)).unwrap();
            for (found, real) in [(s.x, 6.0), (s.y, 11.1), (s.x + s.w, 86.0), (s.y + s.h, 90.3)] {
                assert!((found - real).abs() < 1.6, "{found} {real}");
            }
            assert_eq!(used, house, "a drawing in the middle does not hide the edges");
        }
        assert!(sheet(&picture(Some((60, 80, 860, 650)), true, false)).unwrap().0.w < 60.0, "a line from edge to edge parts it");
        assert!(sheet(&picture(None, false, false)).is_none());
        let framed = image::RgbImage::from_fn(1000, 720, |x, y| {
            let desk = (20..980).contains(&x) && (40..700).contains(&y);
            let paper = (250..750).contains(&x) && (150..600).contains(&y);
            image::Rgb(if desk && !paper { [206; 3] } else { [255; 3] })
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(framed).write_to(&mut bytes, image::ImageFormat::Jpeg).unwrap();
        let (s, used) = sheet(&base64::engine::general_purpose::STANDARD.encode(bytes.into_inner())).unwrap();
        assert!(!used && (s.x - 25.0).abs() < 1.6 && (s.w - 50.0).abs() < 1.6, "a white window around the sheet is not the sheet: {s:?}");
        assert!(sheet("no").is_none());
        // Paint on Windows: the tools are almost white and lie right on the sheet.
        let tools = image::RgbImage::from_fn(1000, 600, |x, y| image::Rgb(match (x, y) {
            (_, 0..80) if x % 40 > 4 || y % 30 > 4 => [246; 3],
            (4..600, 80..470) => [255; 3],
            _ => [205; 3],
        }));
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(tools).write_to(&mut bytes, image::ImageFormat::Jpeg).unwrap();
        let (s, used) = sheet(&base64::engine::general_purpose::STANDARD.encode(bytes.into_inner())).unwrap();
        assert!(!used && (s.y - 13.3).abs() < 1.7 && (s.w - 59.6).abs() < 1.7, "the tools are not part of the sheet: {s:?} {used}");
    }
    #[test]
    fn a_maximized_window_with_an_invisible_frame_is_still_captured() {
        let screen = r(0., 0., 1920., 1080.);
        // What Windows reports for a maximized window: eight pixels past each edge.
        assert_eq!(
            capture_crop(r(-8., -8., 1936., 1096.), screen),
            Some((0, 0, 1920, 1080))
        );
        assert_eq!(
            capture_crop(r(100., 50., 800., 600.), screen),
            Some((100, 50, 800, 600))
        );
        // A second display to the left of the primary one.
        assert_eq!(
            capture_crop(r(-1920., 0., 960., 1080.), r(-1920., 0., 1920., 1080.)),
            Some((0, 0, 960, 1080))
        );
        // A window that really spans two displays is refused.
        assert_eq!(capture_crop(r(1500., 100., 900., 600.), screen), None);
        assert_eq!(capture_crop(r(4000., 100., 900., 600.), screen), None);
    }
    #[test]
    fn only_real_occluders_block_a_capture() {
        let target = r(100., 100., 800., 600.);
        let over = r(300., 200., 400., 300.);
        assert!(covers(over, target, true, false, false));
        assert!(!covers(over, target, false, false, false), "hidden");
        assert!(!covers(over, target, true, true, false), "cloaked");
        assert!(!covers(over, target, true, false, true), "click-through");
        assert!(!covers(
            r(1000., 100., 200., 200.),
            target,
            true,
            false,
            false
        ));
        assert!(!covers(r(300., 200., 0., 0.), target, true, false, false));
    }
    #[test]
    fn a_window_keeps_its_identity_when_its_title_or_size_changes() {
        let a = WindowInfo {
            id: 9,
            pid: 4,
            title: "Loading".into(),
            ..Default::default()
        };
        let b = WindowInfo {
            title: "Inbox (3)".into(),
            bounds: r(0., 0., 10., 10.),
            ..a.clone()
        };
        assert!(same_window(&a, &b));
        assert!(!same_window(
            &a,
            &WindowInfo {
                pid: 5,
                ..a.clone()
            }
        ));
    }
}
