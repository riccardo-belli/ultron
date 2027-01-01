//! Tries the Windows engine on a real desktop: it opens apps, reads them, clicks, types and draws.
//! `cargo run -p reflexdesk --example windows_desktop -- <folder for the pictures> [name of a test]`
//! It uses the mouse and the keyboard for about two minutes, and only touches windows it opened.
#[cfg(not(windows))]
fn main() {
    eprintln!("This test is for Windows");
}

#[cfg(windows)]
fn main() {
    live::main()
}

#[cfg(windows)]
mod live {
    use anyhow::{bail, ensure, Context, Result};
    use base64::Engine as _;
    use reflexdesk::{
        guard::{self, Interlock},
        model::{Action, Frame, Gesture, Rect, Target, WindowInfo},
        platform::{self, DesktopDriver, Native, Pasted, Press},
    };
    use std::{
        io::{BufRead, BufReader, Write},
        path::PathBuf,
        sync::{Arc, Mutex},
        thread,
        time::{Duration, Instant},
    };

    const CTRL: u64 = 0x10_0000;
    const PAGE: &str = r#"<!doctype html><html lang=it><meta charset=utf-8><title>Il giornale di prova</title>
<style>body{font:18px sans-serif;margin:30px;max-width:900px}#velo{position:fixed;left:0;right:0;bottom:0;background:#eee;padding:20px}a{display:block;margin:10px 0}</style>
<h1>Il giornale di prova</h1>
<form action=/cerca><input name=q type=search aria-label="Cerca nel sito" value="vecchia ricerca"><button>Vai</button></form>
<a href=/vulcano>Come nasce un vulcano</a><a href=/caffe>Il caff&egrave; spiegato bene</a>
<p>Un paragrafo qualunque, che parla del mare.</p>
<textarea aria-label="Aggiungi una risposta" rows=3 cols=60></textarea>
<div contenteditable=true role=textbox aria-label="Nota libera" style="border:1px solid;min-height:40px;margin:10px 0"></div>
<button onclick="document.title='Premuto'">Premi qui</button>
<div style="height:3000px"></div><p id=fondo>In fondo alla pagina</p>
<div id=velo>Usiamo i cookie <button onclick="document.getElementById('velo').remove()">Accetta tutti</button></div></html>"#;

    struct Test {
        folder: PathBuf,
        only: Option<String>,
        lock: Arc<Interlock>,
        bad: usize,
        asked: Arc<Mutex<Vec<String>>>,
        site: String,
    }
    fn wait<T>(most: f64, mut read: impl FnMut() -> Option<T>) -> Option<T> {
        let since = Instant::now();
        loop {
            if let Some(found) = read() {
                return Some(found);
            }
            if since.elapsed().as_secs_f64() > most {
                return None;
            }
            thread::sleep(Duration::from_millis(120));
        }
    }
    /// The app in front gets another keyboard, like with Windows and Space.
    fn keyboard(layout: &str) -> Result<()> {
        use windows::{core::HSTRING, Win32::{Foundation::{LPARAM, WPARAM}, UI::{Input::KeyboardAndMouse::{GetKeyboardLayout, LoadKeyboardLayoutW, KLF_ACTIVATE}, WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, PostMessageW}}}};
        unsafe {
            let front = GetForegroundWindow();
            let new = LoadKeyboardLayoutW(&HSTRING::from(layout), KLF_ACTIVATE)?;
            PostMessageW(Some(front), 0x50, WPARAM(0), LPARAM(new.0 as isize))?;
            let now = wait(3., || (GetKeyboardLayout(GetWindowThreadProcessId(front, None)) == new).then_some(()));
            println!("     keyboard {layout}: {}", if now.is_some() { "in use" } else { "not taken by the app" });
        }
        Ok(())
    }
    fn window(app: &str) -> Result<WindowInfo> {
        wait(25., || platform::all_windows().into_iter().next().filter(|w| w.app == app))
            .with_context(|| format!("{app} did not come to the front: {:?}", platform::all_windows().iter().map(|w| format!("{} «{}»", w.app, w.title)).collect::<Vec<_>>()))
    }
    fn target<'a>(f: &'a Frame, name: &str) -> Result<&'a Target> {
        f.targets.iter().find(|t| t.label.trim().eq_ignore_ascii_case(name)).or_else(|| f.targets.iter().find(|t| t.label.to_lowercase().contains(&name.to_lowercase()))).with_context(|| format!("no «{name}» among {:?}", f.targets.iter().map(|t| format!("{}:{}", t.role, t.label)).collect::<Vec<_>>()))
    }
    impl Test {
        fn run(&mut self, name: &str, work: impl FnOnce(&Self) -> Result<String>) {
            if self.only.as_ref().is_some_and(|only| only != name) {
                return;
            }
            let since = Instant::now();
            let done = work(self);
            self.picture(name);
            let ms = since.elapsed().as_millis();
            match done {
                Ok(said) => println!("ok   {name} ({ms} ms) {said}"),
                Err(why) => {
                    self.bad += 1;
                    println!("FAIL {name} ({ms} ms) {why:#}");
                }
            }
        }
        fn picture(&self, name: &str) {
            let display = platform::all_windows().first().and_then(|w| platform::at(w.bounds.x + 5., w.bounds.y + 5.)).map_or(0, |p| p.display);
            if let Some(shot) = platform::snapshot(display, None, 1600., &[], true) {
                let _ = std::fs::write(self.folder.join(format!("{name}.jpg")), base64::engine::general_purpose::STANDARD.decode(shot).unwrap_or_default());
            }
        }
        fn act(&self, w: &WindowInfo, target: &Target, gesture: Gesture) -> Result<()> {
            let ticket = self.lock.begin().with_context(|| format!("the lock is {}", self.lock.state()))?;
            let done = Native.dispatch(w, &Action { target: target.clone(), gesture }, &self.lock, ticket);
            self.lock.stop();
            done
        }
        fn key(&self, w: &WindowInfo, key: &str) -> Result<()> {
            let middle = Target { rect: Rect { x: w.bounds.x + w.bounds.w / 2. - 5., y: w.bounds.y + w.bounds.h / 2. - 5., w: 10., h: 10. }, ..Default::default() };
            self.act(w, &middle, Gesture::Shortcut { key: key.into() })
        }
        fn read(&self) -> Result<Frame> {
            Native.observe(false)
        }
        fn page(&self, browser: &str, path: &str) -> Result<WindowInfo> {
            let url = format!("{}{path}", self.site);
            Native.open_url_in(&url, Some(browser))?;
            let seen = wait(40., || Native.launch_info_auto().ok().filter(|i| i.app == browser && i.document == url));
            ensure!(seen.is_some(), "the page did not come: {:?}", Native.launch_info_auto().map(|i| (i.app, i.title, i.document)));
            window(browser)
        }
    }
    /// A small site on this computer, which writes down what it was asked.
    fn site(asked: Arc<Mutex<Vec<String>>>) -> Result<String> {
        let door = std::net::TcpListener::bind("127.0.0.1:0")?;
        let at = format!("http://127.0.0.1:{}", door.local_addr()?.port());
        thread::spawn(move || {
            for mut line in door.incoming().flatten() {
                let asked = asked.clone();
                thread::spawn(move || {
                    let mut first = String::new();
                    let _ = BufReader::new(&line).read_line(&mut first);
                    let path = first.split(' ').nth(1).unwrap_or("/").to_owned();
                    asked.lock().unwrap().push(path.clone());
                    let body = if path == "/" { PAGE.to_owned() } else { format!("<!doctype html><meta charset=utf-8><title>Pagina {path}</title><h1>Hai aperto {path}</h1><a href=/>Torna</a>") };
                    let _ = write!(line, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                });
            }
        });
        Ok(at)
    }
    fn shell(script: &str) -> Result<String> {
        let out = std::process::Command::new("powershell.exe").args(["-NoProfile", "-Command", script]).output()?;
        ensure!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }

    pub fn main() {
        unsafe {
            let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let mut args = std::env::args().skip(1);
        let folder = PathBuf::from(args.next().unwrap_or_else(|| "esiti".into()));
        std::fs::create_dir_all(&folder).unwrap();
        guard::use_spoken_policy();
        guard::set_incognito_shield(true);
        let asked = Arc::new(Mutex::new(Vec::new()));
        let lock = Arc::new(Interlock::default());
        let mut t = Test { folder, only: args.next(), lock: lock.clone(), bad: 0, asked: asked.clone(), site: site(asked).unwrap() };

        t.run("listen", |t| {
            Native.monitor(t.lock.clone())?;
            ensure!(Native.drive_ready(), "not ready");
            Ok(format!("region {:?}, {} windows, hands off {:.1}s", "", platform::all_windows().len(), platform::hands_off()))
        });
        t.run("windows", |_| Ok(format!("{:?}", platform::all_windows().iter().map(|w| format!("{} «{}» {:?}", w.app, w.title, w.bounds)).collect::<Vec<_>>())));
        t.run("installed", |_| {
            let found: Vec<_> = ["Blocco note", "calcolatrice", "Paint", "esplora file", "Chrome", "edge", "firefox", "Blender", "non esiste proprio"].iter().map(|n| (n, reflexdesk::navigation::installed_application(n))).collect();
            ensure!(found[8].1.is_none() && found[2].1.as_deref() == Some("Paint") && found[0].1.as_deref() == Some("Notepad"), "{found:?}");
            Ok(format!("{found:?}"))
        });
        t.run("notepad", |t| {
            Native.open_app("Blocco note")?;
            let w = window("Notepad")?;
            thread::sleep(Duration::from_millis(900));
            let f = t.read()?;
            let sheet = f.targets.iter().filter(|x| x.editable).max_by(|a, b| (a.rect.w * a.rect.h).total_cmp(&(b.rect.w * b.rect.h))).context(format!("no sheet: {:?}", f.targets.iter().map(|t| (&t.role, &t.label)).collect::<Vec<_>>()))?.clone();
            let text = "Perché no? È così: l'AI parla, città e caffè 😀 {[@#]}";
            let long = "Ciao Anna, domani alle 9:30 porto il contratto (quello nuovo) e 2 caffè: \"così\" ne parliamo con calma. Se piove c'è l'ufficio, altrimenti andiamo giù al bar; il totale è 1.250,00 € + IVA, cioè più o meno quello dell'anno scorso!";
            let cyrillic = "Привет, как дела? Всё хорошо, спасибо.";
            let writes = |text: &str| -> Result<()> {
                let da = Instant::now();
                t.act(&w, &sheet, Gesture::Type { text: text.into(), submit: false })?;
                println!("     {} letters in {} ms", text.chars().count(), da.elapsed().as_millis());
                if wait(3., || platform::focused_holds(w.pid, text).then_some(())).is_none() {
                    anyhow::bail!("the sheet holds something else: {:?}", t.read()?.spans.iter().map(|s| s.text.clone()).collect::<Vec<_>>());
                }
                Ok(())
            };
            let clean = || -> Result<()> { platform::press(&w, &[Press::Key { code: 0, flags: 1 << 20 }, Press::Key { code: 51, flags: 0 }], &|| true) };
            for (layout, name) in [("00000409", "US"), ("00000410", "Italian"), ("00020409", "US with accents")] {
                keyboard(layout)?;
                for text in [text, long, cyrillic] {
                    clean()?;
                    writes(text).with_context(|| format!("{name} keyboard"))?;
                }
            }
            keyboard("00000409")?;
            ensure!(platform::in_field(w.pid), "the cursor is not in the sheet");
            shell("Set-Clipboard -Value 'quello che avevo copiato'")?;
            t.key(&w, "select_all")?;
            let long = "Prima riga\nSeconda riga, più lunga\nTerza";
            let pasted = platform::paste(w.pid, long);
            ensure!(pasted == Pasted::Seen, "{pasted:?}");
            ensure!(platform::focused_holds(w.pid, long), "other words after pasting");
            thread::sleep(Duration::from_millis(300));
            let back = shell("Get-Clipboard")?;
            ensure!(back == "quello che avevo copiato", "the clipboard came back as {back:?}");
            t.key(&w, "select_all")?;
            thread::sleep(Duration::from_millis(200));
            let p = platform::at(sheet.rect.center().0, sheet.rect.center().1).context("nothing under the pointer")?;
            ensure!(p.selected.contains("Seconda riga"), "selected {:?}", p.selected);
            Ok(format!("{} targets, {} ms, sheet {} «{}», pointer {} «{}»", f.targets.len(), f.clocks.ax_scan, sheet.role, sheet.label, p.role, p.label.chars().take(30).collect::<String>()))
        });
        t.run("calculator", |t| {
            Native.open_app("Calcolatrice")?;
            let w = window("Calculator")?;
            thread::sleep(Duration::from_millis(1500));
            platform::press(&w, &[Press::Key { code: 53, flags: 0 }, Press::Text("7*8".into()), Press::Key { code: 36, flags: 0 }], &|| true)?;
            thread::sleep(Duration::from_millis(600));
            let f = t.read()?;
            let all = f.spans.iter().map(|s| s.text.clone()).chain(f.targets.iter().map(|t| t.label.clone())).collect::<Vec<_>>().join(" | ");
            ensure!(all.contains("56"), "no 56 in {all}");
            Ok(format!("{} targets", f.targets.len()))
        });
        t.run("raise", |_| {
            let pad = platform::all_windows().into_iter().find(|w| w.app == "Notepad").context("no Notepad")?;
            ensure!(platform::raise_window(&pad), "not raised");
            ensure!(platform::all_windows()[0].id == pad.id, "another one is in front");
            Native.open_app("calculator")?;
            window("Calculator")?;
            ensure!(platform::all_windows().iter().filter(|w| w.app == "Calculator").count() == 1, "a second calculator");
            Ok(String::new())
        });
        t.run("tile", |_| {
            let pad = platform::all_windows().into_iter().find(|w| w.app == "Notepad").context("no Notepad")?;
            platform::raise_window(&pad);
            Native.window_action("left", None)?;
            thread::sleep(Duration::from_millis(400));
            let left = window("Notepad")?.bounds;
            Native.window_action("maximize", None)?;
            thread::sleep(Duration::from_millis(500));
            let full = window("Notepad")?.bounds;
            ensure!((left.w * 2. - full.w).abs() < 40. && left.x.abs() < 3., "{left:?} {full:?}");
            Native.window_action("center", None)?;
            Ok(format!("{left:?} {full:?}"))
        });
        t.run("covered", |_| {
            let over = "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.TopMost = $true; $f.StartPosition = 'Manual'; $f.SetBounds(200, 220, 300, 200); $f.BackColor = 'Red'; $f.Text = 'Sopra a tutto'; $t = New-Object Windows.Forms.Timer; $t.Interval = 9000; $t.Add_Tick({ $f.Close() }); $t.Start(); [void]$f.ShowDialog()";
            let mut form = std::process::Command::new("powershell.exe").args(["-NoProfile", "-Command", over]).spawn()?;
            let there = wait(15., || platform::all_windows().into_iter().find(|w| w.title == "Sopra a tutto")).context("the window on top did not come")?;
            let pad = platform::all_windows().into_iter().find(|w| w.app == "Notepad").context("no Notepad")?;
            platform::raise_window(&pad);
            Native.window_action("maximize", None)?;
            thread::sleep(Duration::from_millis(600));
            let f = Native.observe(true)?;
            ensure!(f.window.app == "Notepad" && !f.jpeg.is_empty(), "{} was read", f.window.app);
            let seen = |jpeg: &str, place: Rect| -> Result<[u8; 3]> {
                let picture = image::load_from_memory(&base64::engine::general_purpose::STANDARD.decode(jpeg)?)?.to_rgb8();
                let (x, y) = there.bounds.center();
                let at = |v: f64, from: f64, size: f64, pixels: u32| ((v - from) / size * pixels as f64) as u32;
                Ok(picture.get_pixel(at(x, place.x, place.w, picture.width()), at(y + 30., place.y, place.h, picture.height())).0)
            };
            let hidden = seen(&f.jpeg, f.window.bounds)?;
            ensure!(hidden.iter().all(|c| c.abs_diff(0x60) < 14), "the window on top shows: {hidden:?}");
            let screens = Native.displays(true)?;
            let main = screens.iter().find(|s| s.primary).context("no main display")?;
            ensure!(screens.iter().filter(|s| s.primary).count() == 1 && main.windows.iter().any(|w| w.app == "Notepad"), "{screens:?}");
            let whole = platform::snapshot(main.id, None, 1500., &platform::all_windows(), false).context("no picture of the display")?;
            let wide = platform::at(1., 1.).map_or(0, |p| p.display) == main.id;
            let _ = form.kill();
            ensure!(wide && whole.len() > 20_000, "the display is {} bytes", whole.len());
            Ok(format!("hidden {hidden:?}, {} displays", screens.len()))
        });
        t.run("outside", |_| {
            use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOZORDER, SW_RESTORE}};
            let pad = platform::all_windows().into_iter().find(|w| w.app == "Notepad").context("no Notepad")?;
            platform::raise_window(&pad);
            let w = HWND(pad.id as usize as *mut core::ffi::c_void);
            let screen = Native.displays(false)?.into_iter().find(|s| s.primary).context("no main display")?;
            let free = Native.observe(false)?.window.bounds;
            let mut done = Vec::new();
            for (x, y, wide, tall) in [(40, 30, free.w as i32, free.h as i32 * 3 / 2), (free.w as i32 * 2 / 3, free.h as i32 * 2 / 3, 900, 700)] {
                unsafe {
                    let _ = ShowWindow(w, SW_RESTORE);
                    thread::sleep(Duration::from_millis(300));
                    SetWindowPos(w, None, x, y, wide, tall, SWP_NOZORDER | SWP_NOACTIVATE)?;
                }
                thread::sleep(Duration::from_millis(400));
                let before = window("Notepad")?;
                let (b, past) = (before.bounds, before.bounds.y + before.bounds.h);
                ensure!(platform::hover(&before, (b.x + b.w / 2., past - 20.)).is_err(), "the mouse went to a point past the edge, {b:?}");
                let f = Native.observe(true)?;
                let b = f.window.bounds;
                ensure!(b.x > -15. && b.y > -15. && b.x + b.w < free.x + free.w + 15. && b.y + b.h < free.y + free.h + 15., "still past the edge: {b:?} in {free:?} of {screen:?}");
                ensure!(!f.jpeg.is_empty(), "no picture");
                done.push(b);
            }
            Native.window_action("maximize", None)?;
            thread::sleep(Duration::from_millis(500));
            Ok(format!("{done:?}"))
        });
        t.run("capitals", |t| {
            use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP};
            let caps = || unsafe {
                keybd_event(0x14, 0x3a, KEYBD_EVENT_FLAGS(0), 0);
                keybd_event(0x14, 0x3a, KEYEVENTF_KEYUP, 0);
                thread::sleep(Duration::from_millis(150));
            };
            let w = window("Notepad")?;
            t.key(&w, "select_all")?;
            caps();
            let wrote = platform::press(&w, &[Press::Text("Casa Bella, 2 tè".into())], &|| true);
            caps();
            wrote?;
            ensure!(platform::focused_holds(w.pid, "Casa Bella, 2 tè"), "Caps Lock changed the words");
            Ok(String::new())
        });
        t.run("paint", |t| {
            let keep = |name: &str, f: &Frame| std::fs::write(t.folder.join(name), base64::engine::general_purpose::STANDARD.decode(&f.jpeg).unwrap_or_default());
            Native.open_app("Paint")?;
            let w = window("Paint")?;
            Native.window_action("maximize", None)?;
            thread::sleep(Duration::from_millis(2500));
            let f = Native.observe(true)?;
            keep("paint-blank.jpg", &f)?;
            let (sheet, used) = platform::sheet(&f.jpeg).context("no sheet found in the picture")?;
            let w = window("Paint").unwrap_or(w);
            let b = w.bounds;
            let on = |x: f64, y: f64| (b.x + b.w * (sheet.x + sheet.w * x) / 100., b.y + b.h * (sheet.y + sheet.h * y) / 100.);
            let house = vec![
                vec![on(0.3, 0.85), on(0.3, 0.45), on(0.7, 0.45), on(0.7, 0.85), on(0.3, 0.85)],
                vec![on(0.25, 0.45), on(0.5, 0.15), on(0.75, 0.45)],
                vec![on(0.46, 0.85), on(0.46, 0.65), on(0.54, 0.65), on(0.54, 0.85)],
                (0..=32).map(|i| { let a = i as f64 / 32. * std::f64::consts::TAU; on(0.88 + 0.04 * a.cos(), 0.2 + 0.07 * a.sin()) }).collect(),
            ];
            platform::draw(&w, &house, &|| true)?;
            thread::sleep(Duration::from_millis(400));
            let after = Native.observe(true)?;
            keep("paint-drawn.jpg", &after)?;
            let drawn = platform::sheet(&after.jpeg).context("the sheet is gone")?;
            ensure!(drawn.1, "nothing was drawn: {drawn:?}");
            t.picture("paint-drawn-screen");
            platform::press(&w, &[Press::Key { code: 6, flags: CTRL }], &|| true)?;
            ensure!(!used, "the sheet was not blank: {sheet:?}");
            Ok(format!("sheet {sheet:?}, {} targets, {} ms", f.targets.len(), f.clocks.ax_scan))
        });
        for browser in ["Microsoft Edge", "Google Chrome", "Firefox"] {
            let name = browser.split(' ').next_back().unwrap().to_lowercase();
            t.run(&name, |t| {
                let w = t.page(browser, "/")?;
                let f = wait(8., || t.read().ok().filter(|f| target(f, "Accetta tutti").is_ok())).context("the page cannot be read")?;
                let all: Vec<_> = f.targets.iter().map(|t| format!("{}:{}", t.role, t.label)).collect();
                ensure!(f.document.is_some(), "no document");
                ensure!(platform::uncovered(w.pid, &target(&f, "Il caffè spiegato bene")?.rect), "the link is not covered");
                let clicked = target(&f, "Accetta tutti")?.clone();
                t.act(&w, &clicked, Gesture::Click)?;
                let f = wait(4., || t.read().ok().filter(|f| target(f, "Accetta tutti").is_err())).with_context(|| match t.read() {
                    Ok(f) => format!("the banner is still there: {:?} in {:?}, clicked {:?}", target(&f, "Accetta tutti"), f.window, clicked),
                    Err(why) => format!("after the banner the page cannot be read: {why:#}"),
                })?;
                let reply = target(&f, "Aggiungi una risposta")?.clone();
                platform::writes("Grazie mille");
                t.act(&w, &reply, Gesture::Type { text: "Grazie mille".into(), submit: false })?;
                ensure!(wait(2., || platform::focused_holds(w.pid, "Grazie mille").then_some(())).is_some(), "the reply is not there");
                t.act(&w, &reply, Gesture::Type { text: "Grazie a te".into(), submit: false })?;
                ensure!(wait(2., || platform::focused_holds(w.pid, "Grazie a te").then_some(())).is_some(), "the new reply did not take the place of the old one");
                let note = target(&f, "Nota libera")?.clone();
                let words = "Ciao ANNA, ci vediamo alle 9:30: è quasi TUTTO pronto, ok? (Sì, al 50% + IVA) Perché no";
                t.act(&w, &note, Gesture::Type { text: words.into(), submit: false })?;
                ensure!(wait(3., || platform::focused_holds(w.pid, words).then_some(())).is_some(), "the free note holds something else: {:?}", t.read()?.spans.iter().map(|s| s.text.clone()).filter(|s| s.contains("nna") || s.contains("NNA")).collect::<Vec<_>>());
                t.act(&w, target(&f, "Premi qui")?, Gesture::Click)?;
                ensure!(wait(3., || platform::all_windows().first().filter(|w| w.title.starts_with("Premuto")).map(|_| ())).is_some(), "the title did not change");
                t.act(&w, target(&f, "Premi qui")?, Gesture::Scroll { lines: -60 })?;
                thread::sleep(Duration::from_millis(900));
                ensure!(target(&t.read()?, "Premi qui").is_err(), "the page did not scroll");
                t.key(&w, "bottom")?;
                thread::sleep(Duration::from_millis(900));
                ensure!(t.read()?.spans.iter().any(|s| s.text.contains("In fondo")), "the end of the page is not there");
                t.key(&w, "top")?;
                thread::sleep(Duration::from_millis(900));
                let f = t.read()?;
                let search = target(&f, "Cerca nel sito")?.clone();
                ensure!(search.role == "AXSearchField", "the search box is {}", search.role);
                t.act(&w, &search, Gesture::Type { text: "tè verde".into(), submit: true })?;
                ensure!(wait(6., || t.asked.lock().unwrap().iter().any(|p| p == "/cerca?q=t%C3%A8+verde").then_some(())).is_some(), "the site was asked {:?}", t.asked.lock().unwrap());
                t.asked.lock().unwrap().clear();
                thread::sleep(Duration::from_millis(600));
                t.key(&w, "back")?;
                ensure!(wait(8., || Native.launch_info_auto().ok().filter(|i| !i.document.contains("/cerca"))).is_some(), "no way back");
                thread::sleep(Duration::from_millis(600));
                let f = wait(8., || t.read().ok().filter(|f| target(f, "Come nasce un vulcano").is_ok())).context("the first page cannot be read")?;
                let link = target(&f, "Come nasce un vulcano")?;
                let under = platform::at(link.rect.center().0, link.rect.center().1).context("nothing under the pointer")?;
                ensure!(under.label.contains("vulcano"), "under the pointer: {under:?}");
                t.act(&w, link, Gesture::Click)?;
                let at = wait(6., || Native.launch_info_auto().ok().filter(|i| i.document.ends_with("/vulcano")));
                ensure!(at.is_some(), "the link did not open");
                Ok(format!("{} targets in {} ms: {all:?}", f.targets.len(), f.clocks.ax_scan))
            });
        }
        t.run("left", |t| {
            use windows::Win32::UI::Input::KeyboardAndMouse::SwapMouseButton;
            let w = t.page("Microsoft Edge", "/")?;
            let f = wait(8., || t.read().ok().filter(|f| target(f, "Premi qui").is_ok())).context("the page cannot be read")?;
            let _ = unsafe { SwapMouseButton(true) };
            let clicked = t.act(&w, target(&f, "Premi qui")?, Gesture::Click);
            let _ = unsafe { SwapMouseButton(false) };
            clicked?;
            ensure!(wait(3., || platform::all_windows().first().filter(|w| w.title.starts_with("Premuto")).map(|_| ())).is_some(), "the swapped button did not click");
            Ok(String::new())
        });
        t.run("private", |t| {
            let chrome = ["C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"].into_iter().find(|p| std::path::Path::new(p).exists()).context("no Chrome")?;
            std::process::Command::new(chrome).args(["--incognito", "--no-first-run", &format!("{}/segreto", t.site)]).spawn()?;
            let w = wait(15., || platform::all_windows().into_iter().next().filter(|w| w.title == "Incognito")).with_context(|| format!("not recognized: {:?}", platform::all_windows().iter().map(|w| &w.title).collect::<Vec<_>>()))?;
            ensure!(t.read().is_err(), "a private window was read");
            ensure!(platform::pointer().is_none_or(|p| !p.window.contains("segreto")), "the pointer tells its name");
            ensure!(platform::close_window(&w), "not closed");
            thread::sleep(Duration::from_millis(900));
            Ok(String::new())
        });
        t.run("trash", |t| {
            let file = t.folder.join("da buttare àè.txt");
            std::fs::write(&file, "prova")?;
            let file = std::fs::canonicalize(&file)?;
            let file = PathBuf::from(file.to_string_lossy().trim_start_matches(r"\\?\").to_owned());
            ensure!(platform::trash(&file) && !file.exists(), "still there");
            let bin = shell("(New-Object -ComObject Shell.Application).Namespace(10).Items() | ForEach-Object { $_.Name }")?;
            ensure!(bin.contains("da buttare"), "the bin has {bin:?}");
            Ok(String::new())
        });
        t.run("hand", |t| {
            platform::raise_window(&platform::all_windows().into_iter().next().context("no window")?);
            let ticket = t.lock.begin().context("busy")?;
            // The hand of the user, seen from here, is an input without our mark.
            shell("Add-Type -MemberDefinition '[DllImport(\"user32.dll\")] public static extern void keybd_event(byte k, byte s, uint f, System.UIntPtr e);' -Name U -Namespace W; [W.U]::keybd_event(0x10,0,0,[UIntPtr]::Zero); [W.U]::keybd_event(0x10,0,2,[UIntPtr]::Zero)")?;
            thread::sleep(Duration::from_millis(200));
            let (live, state, rest) = (t.lock.live(ticket), t.lock.state(), platform::hands_off());
            t.lock.stop();
            ensure!(!live && state == "paused" && rest < 2., "live {live}, {state}, {rest}");
            Ok(String::new())
        });
        t.run("volume", |_| match Native.system_command("set volume to 20") {
            Ok(said) => Ok(format!("{said:?}")),
            Err(why) if format!("{why:#}").contains("0x80070490") => Ok("no speakers on this computer".into()),
            Err(why) => bail!("{why:#}"),
        });
        t.run("close", |_| {
            ensure!(!platform::system_asks(), "Windows asks something");
            for w in platform::all_windows().into_iter().filter(|w| ["Calculator", "Google Chrome", "Microsoft Edge", "Firefox"].contains(&w.app.as_str())) {
                platform::close_window(&w);
            }
            thread::sleep(Duration::from_millis(1500));
            let left = platform::all_windows();
            ensure!(!left.iter().any(|w| w.app == "Calculator"), "still open: {left:?}");
            Ok(format!("{:?}", left.iter().map(|w| &w.app).collect::<Vec<_>>()))
        });
        println!("{} failed", t.bad);
        std::process::exit(i32::from(t.bad > 0));
    }
}
