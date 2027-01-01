//! Le app senza pulsanti da leggere, come Paintbrush e Blender: si disegna, si clicca un punto e si
//! premono le scorciatoie dell'app.

use reflexdesk::model::Rect;
use reflexdesk::platform::Press;
use serde::Serialize;

/// Un tratto, da 0 a 100 dentro il foglio.
#[derive(Debug, Clone, PartialEq)]
pub enum Tratto {
    Linea(Vec<(f64, f64)>),
    /// Centro e raggio. Il raggio è in percentuale della larghezza, così resta tondo.
    Cerchio(f64, f64, f64),
}

/// Un pezzo di un modello in 3D, in metri. `dove` è il centro della base, il davanti guarda verso y negativo.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pezzo {
    pub nome: String,
    pub forma: &'static str,
    pub dove: [f64; 3],
    pub lati: [f64; 3],
    pub colore: String,
    /// Gradi attorno a x, y e z.
    pub gira: [f64; 3],
}

impl std::fmt::Display for Pezzo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let terna = |t: &[f64; 3]| t.map(|n| n.to_string()).join(",");
        write!(f, "{}: {} {} {} {}", self.nome, self.forma, terna(&self.dove), terna(&self.lati), self.colore)?;
        if self.gira == [0.0; 3] { Ok(()) } else { write!(f, " {}", terna(&self.gira)) }
    }
}

/// Un modello per Blender, che si può leggere mentre viene ancora scritto.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Modello {
    /// «new» è un modello nuovo, «add» si aggiunge all'ultimo, «again» prende il suo posto.
    pub come: Option<&'static str>,
    pub pezzi: Vec<Pezzo>,
    /// Non arriva più niente.
    pub chiuso: bool,
    /// È arrivato tutto: chi scriveva non si è fermato a metà.
    pub intero: bool,
}

/// Un gesto sulla finestra davanti. Il foglio e i punti sono in percentuale della finestra.
#[derive(Debug, Clone, PartialEq)]
pub enum Gesto {
    Disegna { foglio: Rect, tratti: Vec<Tratto> },
    Clicca(f64, f64),
    Tasti(Vec<Press>),
}

const MASSIMO: usize = 80;

fn punto(s: &str) -> Option<(f64, f64)> {
    let (x, y) = s.trim().trim_matches(['(', ')']).split_once(',')?;
    let (x, y): (f64, f64) = (x.trim().parse().ok()?, y.trim().parse().ok()?);
    ((-1.0..=101.0).contains(&x) && (-1.0..=101.0).contains(&y)).then(|| (x.clamp(0.0, 100.0), y.clamp(0.0, 100.0)))
}

/// Una linea per i suoi punti, oppure un cerchio. «85,14,5» da solo è un cerchio a cui manca il nome.
fn tratto(scritto: &str) -> Option<Tratto> {
    let scritto = scritto.to_lowercase();
    let cerchio = scritto.strip_prefix("circle").or_else(|| Some(scritto.as_str()).filter(|s| !s.contains(' ') && s.matches(',').count() == 2));
    if let Some(cerchio) = cerchio {
        let n: Vec<f64> = cerchio.split([',', ' ']).filter(|p| !p.is_empty()).map(|p| p.parse().ok()).collect::<Option<_>>()?;
        let [x, y, r] = n[..] else { return None };
        return ((0.0..=100.0).contains(&x) && (0.0..=100.0).contains(&y) && (0.5..=60.0).contains(&r)).then_some(Tratto::Cerchio(x, y, r));
    }
    let punti: Vec<(f64, f64)> = scritto.trim_start_matches("line ").split_whitespace().map(punto).collect::<Option<_>>()?;
    // Un tratto di un punto solo sarebbe un clic, e un clic qui non si controlla.
    (punti.len() >= 2 && punti.windows(2).map(|p| (p[0].0 - p[1].0).hypot(p[0].1 - p[1].1)).sum::<f64>() >= 1.0).then_some(Tratto::Linea(punti))
}

/// «draw 20,12,98,95: 10,90 10,50 50,20 90,50 90,90 10,90; circle 80,15,6»
fn disegno(resto: &str) -> Option<Gesto> {
    let (area, tratti) = resto.split_once(':')?;
    let lati: Vec<f64> = area.split([',', ' ']).filter(|p| !p.is_empty()).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [x1, y1, x2, y2] = lati[..] else { return None };
    if !(0.0..=100.0).contains(&x1) || !(0.0..=100.0).contains(&y1) || x2 > 100.0 || y2 > 100.0 || x2 - x1 < 5.0 || y2 - y1 < 5.0 {
        return None;
    }
    let foglio = Rect { x: x1, y: y1, w: x2 - x1, h: y2 - y1 };
    // A volte manca il punto e virgola: «88,18 circle 88,18,6» è un cerchio.
    let tratti = tratti.to_lowercase().replace("circle", ";circle").replace("line ", ";line ");
    // Un tratto scritto male si salta: il resto del disegno resta buono.
    let fatti: Vec<Tratto> = tratti.split([';', '\n']).map(str::trim).filter(|t| !t.is_empty()).filter_map(tratto).collect();
    (!fatti.is_empty() && fatti.len() <= MASSIMO).then_some(Gesto::Disegna { foglio, tratti: fatti })
}

/// «Tetto: roof 0,0,2.6 4.8,4,1.8 #b8452f 0,0,90». Il nome, il colore e la rotazione possono mancare.
fn pezzo(scritto: &str) -> Option<Pezzo> {
    const FORME: &[(&str, &str)] = &[("box", "box"), ("cube", "box"), ("sphere", "sphere"), ("cylinder", "cylinder"), ("cone", "cone"), ("pyramid", "pyramid"), ("roof", "roof")];
    let (nome, resto) = scritto.split_once(':').map_or(("", scritto), |(n, r)| (n.trim().trim_matches('"'), r));
    let mut parti = resto.split_whitespace();
    let detta = parti.next()?.to_lowercase();
    let forma = FORME.iter().find(|(n, _)| *n == detta)?.1;
    let (mut terne, mut colore) = (Vec::new(), None);
    for parte in parti {
        if let Some(cifre) = parte.strip_prefix('#') {
            let cifre = match cifre.len() {
                3 => cifre.chars().flat_map(|c| [c, c]).collect(),
                _ => cifre.to_lowercase(),
            };
            colore = Some(format!("#{cifre}")).filter(|c| c.len() == 7 && c[1..].chars().all(|c| c.is_ascii_hexdigit()));
            continue;
        }
        let n: Vec<f64> = parte.trim_matches([',', '(', ')']).split(',').map(|n| n.parse().ok().filter(|n: &f64| n.is_finite() && n.abs() <= 1000.0)).collect::<Option<_>>()?;
        terne.push(match n[..] {
            [x, y, z] => [x, y, z],
            // Una sfera larga due si scrive anche con un numero solo.
            [lato] if terne.len() == 1 => [lato; 3],
            _ => return None,
        });
    }
    let (dove, lati, gira) = match terne[..] {
        [dove, lati] => (dove, lati, [0.0; 3]),
        [dove, lati, gira] => (dove, lati, gira),
        _ => return None,
    };
    if lati.iter().any(|l| *l <= 0.0) {
        return None;
    }
    let nome: String = nome.chars().filter(|c| c.is_alphanumeric() || " '-".contains(*c)).take(40).collect();
    Some(Pezzo {
        nome: if nome.trim().is_empty() { forma.to_owned() } else { nome.trim().to_owned() },
        forma, dove, lati: lati.map(|l| l.max(0.01)), colore: colore.unwrap_or_else(|| "#b8b8b8".into()), gira,
    })
}

/// «new: Muri: box 0,0,0 4,3,2.6 #efe0c2; Tetto: roof 0,0,2.6 4.8,4,1.8 #b8452f». Finché il testo sta
/// arrivando l'ultimo pezzo può essere a metà e non conta. Un pezzo scritto male si salta.
pub fn modello(testo: &str, chiuso: bool) -> Modello {
    let trovato = testo.lines().scan(0, |da, riga| {
        let inizio = *da;
        *da += riga.len() + 1;
        Some((inizio, riga))
    }).find_map(|(da, riga)| {
        let (capo, _) = riga.split_once(':')?;
        let come = ["new", "add", "again"].into_iter().find(|c| capo.trim_matches([' ', '*', '`']).eq_ignore_ascii_case(c))?;
        Some((come, da + capo.len() + 1))
    });
    let Some((come, da)) = trovato else { return Modello { chiuso, intero: chiuso, ..Modello::default() } };
    let mut scritti: Vec<&str> = testo.get(da..).unwrap_or_default().split([';', '\n']).collect();
    if !chiuso {
        scritti.pop();
    }
    Modello { come: Some(come), pezzi: scritti.into_iter().filter_map(|p| pezzo(p.trim())).take(MASSIMO).collect(), chiuso, intero: chiuso }
}

/// I tratti in punti dello schermo. Si resta un po' dentro il foglio, perché il bordo si legge a occhio.
pub fn da_tracciare(finestra: &Rect, foglio: &Rect, tratti: &[Tratto]) -> Vec<Vec<(f64, f64)>> {
    let (x0, y0) = sullo_schermo(finestra, (foglio.x + foglio.w * 0.02, foglio.y + foglio.h * 0.02));
    let (w, h) = (finestra.w * foglio.w * 0.0096, finestra.h * foglio.h * 0.0096);
    let dentro = |x: f64, y: f64| (x.clamp(x0, x0 + w), y.clamp(y0, y0 + h));
    tratti.iter().map(|t| match t {
        Tratto::Linea(punti) => punti.iter().map(|(x, y)| dentro(x0 + w * x / 100.0, y0 + h * y / 100.0)).collect(),
        Tratto::Cerchio(x, y, r) => (0..=32).map(|i| {
            let a = f64::from(i) / 32.0 * std::f64::consts::TAU;
            dentro(x0 + w * (x + r * a.cos()) / 100.0, y0 + h * y / 100.0 + w * r * a.sin() / 100.0)
        }).collect(),
    }).collect()
}

const COMANDO: u64 = 1 << 20;
const MAIUSCOLO: u64 = 1 << 17;
const OPZIONE: u64 = 1 << 19;
const CONTROLLO: u64 = 1 << 18;

/// Le posizioni dei tasti, uguali sulla tastiera italiana per lettere e cifre.
fn codice(tasto: &str) -> Option<i32> {
    const LETTERE: &[(&str, i32)] = &[("a", 0), ("s", 1), ("d", 2), ("f", 3), ("h", 4), ("g", 5), ("z", 6), ("x", 7), ("c", 8), ("v", 9), ("b", 11), ("q", 12), ("w", 13), ("e", 14), ("r", 15), ("y", 16), ("t", 17), ("1", 18), ("2", 19), ("3", 20),
        ("4", 21), ("6", 22), ("5", 23), ("9", 25), ("7", 26), ("8", 28), ("0", 29), ("o", 31), ("u", 32), ("i", 34), ("p", 35), ("l", 37), ("j", 38), ("k", 40), ("n", 45), ("m", 46),
        ("enter", 36), ("return", 36), ("tab", 48), ("space", 49), ("escape", 53), ("esc", 53), ("delete", 51), ("backspace", 51), ("left", 123), ("right", 124), ("down", 125), ("up", 126), ("home", 115), ("f2", 120), ("f3", 99), ("f9", 101), ("f12", 111)];
    LETTERE.iter().find(|(n, _)| *n == tasto).map(|(_, c)| *c)
}

/// «press keys shift+a, "cube", enter»
fn tasti(resto: &str) -> Option<Gesto> {
    let mut premuti = Vec::new();
    for parte in resto.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if let Some(testo) = parte.strip_prefix(['"', '“']) {
            let testo = testo.trim_end_matches(['"', '”']);
            if testo.is_empty() || testo.chars().count() > 40 || testo.chars().any(char::is_control) {
                return None;
            }
            premuti.push(Press::Text(testo.to_owned()));
            continue;
        }
        let basso = parte.to_lowercase();
        let (mut segni, mut tasto) = (0, None);
        for pezzo in basso.split('+').map(str::trim) {
            match pezzo {
                "cmd" | "command" => segni |= COMANDO,
                "shift" => segni |= MAIUSCOLO,
                "alt" | "option" => segni |= OPZIONE,
                "ctrl" | "control" => segni |= CONTROLLO,
                altro if tasto.is_none() => tasto = Some(codice(altro)?),
                _ => return None,
            }
        }
        let codice = tasto?;
        // Uscire dall'app o chiudere il documento non è un gesto del disegno.
        if segni & COMANDO != 0 && [12, 13, 51, 36, 48, 49].contains(&codice) {
            return None;
        }
        premuti.push(Press::Key { code: codice, flags: segni });
    }
    (!premuti.is_empty() && premuti.len() <= 12).then_some(Gesto::Tasti(premuti))
}

/// Vuoto quando l'ordine non è di questi. `Some(None)` quando lo è ma è scritto male.
pub fn leggi(ordine: &str) -> Option<Option<Gesto>> {
    let ordine = ordine.trim();
    let dopo = |capo: &str| ordine.get(..capo.len()).filter(|c| c.eq_ignore_ascii_case(capo)).map(|_| ordine[capo.len()..].trim());
    if let Some(resto) = dopo("draw ") {
        return Some(disegno(resto));
    }
    if let Some(resto) = dopo("click at ") {
        return Some(punto(&resto.replace(", ", ",")).map(|(x, y)| Gesto::Clicca(x, y)));
    }
    dopo("press keys ").map(tasti)
}

/// Da percentuale della finestra a punti dello schermo.
pub fn sullo_schermo(finestra: &Rect, (x, y): (f64, f64)) -> (f64, f64) {
    (finestra.x + finestra.w * x / 100.0, finestra.y + finestra.h * y / 100.0)
}

/// Le app dove un tasto o un clic senza nome può mandare, pagare, cancellare o dare un comando.
pub fn app_delicata(app: &str) -> bool {
    let app = app.to_lowercase();
    reflexdesk::navigation::is_browser(&app) || ["chrome", "safari", "firefox", "arc", "edge", "brave", "opera", "vivaldi", "terminal", "terminale", "iterm", "warp", "ghostty", "kitty", "alacritty", "wezterm", "hyper", "code", "cursor", "windsurf", "zed", "xcode",
        "whatsapp", "messaggi", "messages", "telegram", "slack", "discord", "teams", "mail", "outlook", "signal", "messenger", "skype", "spark", "superhuman", "thunderbird", "beeper", "facetime", "zoom", "finder", "explorer", "store", "powershell", "pwsh", "cmd", "prompt", "registry", "impostazioni", "settings", "installer", "installazione", "keychain", "password", "1password", "bitwarden",
        "app store", "wallet", "foto", "photos", "calendar", "calendario", "contatti", "contacts", "promemoria", "reminders"].iter().any(|n| app == *n || app.split(' ').any(|p| p == *n))
}

/// Tasti che toccano solo il testo di un campo: seleziona tutto, annulla, frecce, cancella. Invio no, in una chat manda.
pub fn ritocca_il_testo(gesto: &Gesto) -> bool {
    let Gesto::Tasti(tasti) = gesto else { return false };
    tasti.iter().all(|t| match t {
        Press::Key { code: 0, flags } => *flags == COMANDO,
        Press::Key { code: 6, flags } => *flags == COMANDO || *flags == COMANDO | MAIUSCOLO,
        Press::Key { code: 51, flags } => *flags == 0,
        Press::Key { code: 115 | 123..=126, flags } => flags & CONTROLLO == 0,
        _ => false,
    })
}

/// Dove si disegna: lì cancellare e confermare sono gesti di ogni momento e si annullano.
pub fn app_da_disegno(app: &str) -> bool {
    let app = app.to_lowercase();
    ["paintbrush", "blender", "gimp", "krita", "inkscape", "figma", "sketch", "affinity", "photoshop", "illustrator", "pixelmator", "freeform", "excalidraw", "freecad", "sketchup", "cinema 4d", "tldraw", "paper", "paint"].iter().any(|n| app.contains(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn si_leggono_i_gesti() {
        let Some(Some(Gesto::Disegna { foglio, tratti })) = leggi("draw 20,10,100,90: 10,90 10,50 50,20 90,50 90,90 10,90; 40,90 40,65 60,65 60,90; circle 50,50,6") else { panic!() };
        let finestra = Rect { x: 100.0, y: 50.0, w: 1000.0, h: 500.0 };
        let casa = da_tracciare(&finestra, &foglio, &tratti);
        assert_eq!((casa.len(), casa[0].len(), casa[2].len()), (3, 6, 33));
        assert!(casa.iter().flatten().all(|(x, y)| (300.0..=1100.0).contains(x) && (100.0..=500.0).contains(y)), "dentro il foglio");
        let lato = |f: fn(&(f64, f64)) -> f64| { let v: Vec<f64> = casa[2].iter().map(f).collect(); v.iter().copied().fold(f64::MIN, f64::max) - v.iter().copied().fold(f64::MAX, f64::min) };
        assert!((lato(|p| p.0) - lato(|p| p.1)).abs() < 1.0, "un cerchio resta tondo");
        let Some(Some(Gesto::Disegna { tratti, .. })) = leggi("draw 1,7,99,94: 30,85 30,45; 85,14,5; 10,900 5,5; 5,85 95,85") else { panic!() };
        assert!(matches!(tratti[..], [Tratto::Linea(_), Tratto::Cerchio(..), Tratto::Linea(_)]), "il sole senza nome resta, il tratto sbagliato no");
        let Some(Some(Gesto::Disegna { tratti, .. })) = leggi("draw 1,7,99,94: 22,88 22,42; 62,50 62,60 72,60; 88,18 circle 88,18,6") else { panic!() };
        assert!(matches!(tratti[..], [Tratto::Linea(_), Tratto::Linea(_), Tratto::Cerchio(88.0, 18.0, 6.0)]), "il cerchio resta anche senza il punto e virgola");
        assert_eq!(leggi("click at 45, 60"), Some(Some(Gesto::Clicca(45.0, 60.0))));
        assert_eq!(leggi("press keys shift+a, \"cube\", enter"), Some(Some(Gesto::Tasti(vec![Press::Key { code: 0, flags: MAIUSCOLO }, Press::Text("cube".into()), Press::Key { code: 36, flags: 0 }]))));
        for male in ["draw 20,10,100,90: 10,90", "draw 20,10: 1,1 2,2", "draw 20,10,100,90: 10,900 5,5", "click at 400,20", "press keys cmd+q", "press keys cmd+delete", "press keys command+space, \"Paintbrush\", enter", "press keys boh", "press keys"] {
            assert!(!matches!(leggi(male), Some(Some(_))), "{male}");
        }
        let nel_testo = |o: &str| matches!(leggi(o), Some(Some(g)) if ritocca_il_testo(&g));
        for si in ["press keys cmd+a", "press keys cmd+a, delete", "press keys cmd+z", "press keys shift+left, shift+left"] {
            assert!(nel_testo(si), "{si}");
        }
        for no in ["press keys enter", "press keys cmd+a, enter", "press keys a", "press keys cmd+s", "press keys cmd+a, \"ciao\"", "press keys ctrl+up", "click at 45,60"] {
            assert!(!nel_testo(no), "{no}");
        }
        assert_eq!(leggi("Click \"Salva\""), None);
        assert_eq!(leggi("press Escape"), None);
    }

    #[test]
    fn un_modello_si_legge_mentre_arriva() {
        const TESTO: &str = "new: Muri: box 0,0,0 4,3,2.6 #EFE0C2; Tetto: roof 0,0,2.6 4.8,4,1.8 #b52 0,0,90; sphere 4,2,5 1.5 #ffd23f; Nuvola: blob 1,1,1 2,2,2; Porta: box 0,-1.5,0 1,0.1,1.8";
        let tutto = modello(TESTO, true);
        assert_eq!(tutto.pezzi.iter().map(|p| (p.nome.as_str(), p.forma, p.colore.as_str())).collect::<Vec<_>>(), [("Muri", "box", "#efe0c2"), ("Tetto", "roof", "#bb5522"), ("sphere", "sphere", "#ffd23f"), ("Porta", "box", "#b8b8b8")]);
        assert_eq!((tutto.come, tutto.pezzi[1].gira, tutto.pezzi[2].lati), (Some("new"), [0.0, 0.0, 90.0], [1.5; 3]));
        // A ogni parola che arriva i pezzi sono sempre l'inizio di quelli finali: mai uno letto a metà.
        for fino in 0..TESTO.len() {
            let finora = modello(&TESTO[..fino], false).pezzi;
            assert_eq!(finora[..], tutto.pezzi[..finora.len()], "{fino}");
        }
        let riscritto = format!("again: {}", tutto.pezzi.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "));
        assert_eq!(modello(&riscritto, true), Modello { come: Some("again"), ..tutto }, "quello che si rimanda al modello è quello che si era letto");
        assert_eq!(modello("Ecco il modello:\nadd: Albero: cone 3,0,0 1,1,2 #2f7a3a\nPino: cone 5,0,0 1,1,2 #2f7a3a", true).pezzi.len(), 2);
        for male in ["build a house", "new: Muri: box 0,0 4,3,2", "new: Muri: box 0,0,0 4,0,2", "new: Muri: box 0,0,0 4,NaN,2", "new: Muri: box 0,0,0 9999,1,2", "new: x: import os; y: rm -rf"] {
            assert!(modello(male, true).pezzi.is_empty(), "{male}");
        }
        assert_eq!(modello("new: M\"+__import__('os'): box 0,0,0 1,1,1 #fff", true).pezzi[0].nome, "Mimport'os'", "nel nome restano solo lettere e cifre");
    }

    #[test]
    fn nei_browser_e_nelle_chat_niente_gesti_alla_cieca() {
        for si in ["Google Chrome", "WhatsApp", "Terminal", "Finder", "Mail", "System Settings", "Visual Studio Code", "File Explorer", "Windows PowerShell", "Microsoft Store"] {
            assert!(app_delicata(si), "{si}");
        }
        for no in ["Paintbrush", "Paint", "Blender", "Freeform"] {
            assert!(!app_delicata(no) && app_da_disegno(no), "{no}");
        }
    }
}
