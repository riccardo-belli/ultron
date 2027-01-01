//! Quello che non ha bisogno di un modello: la frase italiana, l'ordine per il motore e che cosa
//! dire mentre lo esegue. «Apri YouTube» parte in pochi millisecondi.

use buadive_core::italian::{command, fold, likeness, plain};

#[derive(Debug, Clone, PartialEq)]
pub enum Azione {
    /// Un ordine in inglese, la lingua che il motore capisce.
    Ordine(String),
    /// Una cartella dell'utente, aperta nel Finder.
    Cartella(&'static str),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Subito {
    pub azione: Azione,
    pub frase: String,
}

impl Subito {
    fn ordine(ordine: impl Into<String>, frase: impl Into<String>) -> Self {
        Self { azione: Azione::Ordine(ordine.into()), frase: frase.into() }
    }
}

/// Comandi senza un nome dentro.
const FISSI: &[(&str, &str, &str)] = &[
    ("go back", "go back", "Torno indietro."),
    ("go forward", "go forward", "Vado avanti."),
    ("refresh page", "refresh page", "Ricarico la pagina."),
    ("close tab", "close tab", "Chiudo la scheda."),
    ("new tab", "new tab", "Apro una nuova scheda."),
    ("next tab", "next tab", "Passo alla scheda dopo."),
    ("previous tab", "previous tab", "Passo alla scheda prima."),
    ("reopen closed tab", "reopen closed tab", "Riapro la scheda."),
    ("undo", "undo", "Annullo."),
    ("redo", "redo", "Ripristino."),
    ("copy", "copy", "Copio."),
    ("select all", "select all", "Seleziono tutto."),
    ("zoom in", "zoom in", "Ingrandisco."),
    ("zoom out", "zoom out", "Rimpicciolisco."),
    ("reset zoom", "reset zoom", "Rimetto lo zoom normale."),
    ("find on page", "find on page", "Apro la ricerca nella pagina."),
    ("press escape", "press escape", "Fatto."),
    ("volume up", "volume up", "Alzo il volume."),
    ("volume down", "volume down", "Abbasso il volume."),
    ("mute", "mute", "Tolgo l'audio."),
    ("unmute", "unmute", "Rimetto l'audio."),
    ("next track", "next track", "Passo alla prossima."),
    ("previous track", "previous track", "Torno a quella prima."),
    ("pause", "pause", "Metto in pausa."),
    ("play", "play", "Riprendo."),
    ("fullscreen", "fullscreen", "Schermo intero."),
    ("exit fullscreen", "exit fullscreen", "Esco dallo schermo intero."),
    ("minimize window", "minimize window", "Riduco la finestra."),
    ("scroll down", "scroll down", "Scorro."),
    ("scroll down a bit", "scroll down a bit", "Scorro un po'."),
    ("scroll up", "scroll up", "Torno su."),
    ("scroll up a bit", "scroll up a bit", "Torno un po' su."),
    ("scroll to the top", "scroll to the top", "Vado in cima."),
    ("scroll to the bottom", "scroll to the bottom", "Vado in fondo."),
];

/// App chiamate in italiano o per abbreviazione: nome detto, nome vero, nome da leggere.
const APP: &[(&str, &str, &str)] = &[
    ("chrome", "Google Chrome", "Chrome"),
    ("google chrome", "Google Chrome", "Chrome"),
    ("crome", "Google Chrome", "Chrome"),
    ("krome", "Google Chrome", "Chrome"),
    ("browser", "Google Chrome", "Chrome"),
    ("calcolatrice", "Calculator", "la calcolatrice"),
    ("foto", "Photos", "Foto"),
    ("impostazioni", "System Settings", "Impostazioni"),
    ("impostazioni di sistema", "System Settings", "Impostazioni"),
    ("preferenze", "System Settings", "Impostazioni"),
    ("word", "Microsoft Word", "Word"),
    ("excel", "Microsoft Excel", "Excel"),
    ("powerpoint", "Microsoft PowerPoint", "PowerPoint"),
    ("teams", "Microsoft Teams", "Teams"),
    ("whatsapp", "WhatsApp", "WhatsApp"),
    ("vs code", "Visual Studio Code", "Visual Studio Code"),
    ("visual studio", "Visual Studio Code", "Visual Studio Code"),
    ("chat gpt", "ChatGPT", "ChatGPT"),
    ("cloud", "Claude", "Claude"),
];

#[cfg(target_os = "macos")]
const APP_DI_QUI: &[(&str, &str, &str)] = &[
    ("safari", "Safari", "Safari"),
    ("note", "Notes", "Note"),
    ("le note", "Notes", "Note"),
    ("calendario", "Calendar", "Calendario"),
    ("mail", "Mail", "Mail"),
    ("posta", "Mail", "Mail"),
    ("la posta", "Mail", "Mail"),
    ("messaggi", "Messages", "Messaggi"),
    ("musica", "Music", "Musica"),
    ("promemoria", "Reminders", "Promemoria"),
    ("mappe", "Maps", "Mappe"),
    ("orologio", "Clock", "Orologio"),
    ("meteo", "Weather", "Meteo"),
    ("contatti", "Contacts", "Contatti"),
    ("rubrica", "Contacts", "Contatti"),
    ("anteprima", "Preview", "Anteprima"),
    ("libri", "Books", "Libri"),
    ("finder", "Finder", "il Finder"),
    ("file explorer", "Finder", "il Finder"),
    ("terminale", "Terminal", "il Terminale"),
    ("app store", "App Store", "App Store"),
];

/// Quelle che mancano qui si trovano nel menu Start con il loro nome: «Orologio», «Meteo», «Mappe». Due righe
/// con lo stesso nome detto: vale la prima installata.
#[cfg(any(windows, test))]
const APP_DI_WINDOWS: &[(&str, &str, &str)] = &[
    ("browser", "Microsoft Edge", "Edge"),
    ("edge", "Microsoft Edge", "Edge"),
    ("safari", "Microsoft Edge", "Edge"),
    ("note", "Notepad", "Blocco note"),
    ("le note", "Notepad", "Blocco note"),
    ("blocco note", "Notepad", "Blocco note"),
    ("il blocco note", "Notepad", "Blocco note"),
    ("paint", "Paint", "Paint"),
    ("paintbrush", "Paint", "Paint"),
    ("esplora file", "File Explorer", "Esplora file"),
    ("esplora risorse", "File Explorer", "Esplora file"),
    ("file explorer", "File Explorer", "Esplora file"),
    ("finder", "File Explorer", "Esplora file"),
    ("terminale", "Windows Terminal", "il Terminale"),
    ("gestione attivita", "Task Manager", "Gestione attività"),
    ("impostazioni di windows", "System Settings", "Impostazioni"),
    ("mail", "Microsoft Outlook", "Outlook"),
    ("posta", "Microsoft Outlook", "Outlook"),
    ("la posta", "Microsoft Outlook", "Outlook"),
    ("store", "Microsoft Store", "Microsoft Store"),
    ("app store", "Microsoft Store", "Microsoft Store"),
];
#[cfg(windows)]
use APP_DI_WINDOWS as APP_DI_QUI;

fn app_dette(nome: &str) -> impl Iterator<Item = &'static (&'static str, &'static str, &'static str)> {
    APP.iter().chain(APP_DI_QUI).filter(move |(chiave, ..)| *chiave == nome)
}

/// Siti chiamati per nome: nome detto, indirizzo, nome da leggere.
const SITI: &[(&str, &str, &str)] = &[
    ("youtube", "https://www.youtube.com/", "YouTube"),
    ("youtube studio", "https://studio.youtube.com/", "YouTube Studio"),
    ("google", "https://www.google.com/", "Google"),
    ("gmail", "https://mail.google.com/", "Gmail"),
    ("google drive", "https://drive.google.com/", "Drive"),
    ("drive", "https://drive.google.com/", "Drive"),
    ("google docs", "https://docs.google.com/document/", "Documenti Google"),
    ("google documenti", "https://docs.google.com/document/", "Documenti Google"),
    ("google sheets", "https://docs.google.com/spreadsheets/", "Fogli Google"),
    ("google calendar", "https://calendar.google.com/", "Google Calendar"),
    ("google maps", "https://www.google.com/maps", "Google Maps"),
    ("chatgpt", "https://chatgpt.com/", "ChatGPT"),
    ("claude", "https://claude.ai/", "Claude"),
    ("gemini", "https://gemini.google.com/", "Gemini"),
    ("linkedin", "https://www.linkedin.com/", "LinkedIn"),
    ("github", "https://github.com/", "GitHub"),
    ("instagram", "https://www.instagram.com/", "Instagram"),
    ("facebook", "https://www.facebook.com/", "Facebook"),
    ("tiktok", "https://www.tiktok.com/", "TikTok"),
    ("tik tok", "https://www.tiktok.com/", "TikTok"),
    ("twitter", "https://x.com/", "X"),
    ("reddit", "https://www.reddit.com/", "Reddit"),
    ("amazon", "https://www.amazon.it/", "Amazon"),
    ("netflix", "https://www.netflix.com/", "Netflix"),
    ("wikipedia", "https://it.wikipedia.org/", "Wikipedia"),
    ("notion", "https://www.notion.so/", "Notion"),
    ("fish audio", "https://fish.audio/", "Fish Audio"),
    ("fishaudio", "https://fish.audio/", "Fish Audio"),
    ("repubblica", "https://www.repubblica.it/", "Repubblica"),
    ("corriere", "https://www.corriere.it/", "il Corriere"),
    ("corriere della sera", "https://www.corriere.it/", "il Corriere"),
    ("ansa", "https://www.ansa.it/", "l'Ansa"),
    ("il sole", "https://www.ilsole24ore.com/", "Il Sole"),
    ("il sole 24 ore", "https://www.ilsole24ore.com/", "Il Sole 24 Ore"),
];

const CARTELLE: &[(&str, &str, &str)] = &[
    ("downloads", "Downloads", "i download"),
    ("documents", "Documents", "i documenti"),
    ("desktop", "Desktop", "la scrivania"),
    ("pictures folder", "Pictures", "le immagini"),
];

fn indirizzo(base: &str, chiave: &str, cosa: &str) -> String {
    let mut url = format!("{base}?{chiave}=");
    for b in cosa.trim().bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => url.push(b as char),
            b' ' => url.push('+'),
            _ => url.push_str(&format!("%{b:02X}")),
        }
    }
    url
}

/// «Cerca Blender, vedi se riesci a scaricarlo»: dopo la ricerca c'è altro da fare, e quello lo decide il modello.
fn ha_un_seguito(testo: &str) -> bool {
    const VERBI: &[&str] = &["vedi", "guarda", "scarica", "scaricami", "scaricalo", "scaricala", "apri", "aprimi", "aprilo", "clicca", "dimmi", "leggi", "leggimi", "fammi", "trova", "trovami", "poi", "prendi", "scegli", "riassumi", "spiegami", "confronta", "manda", "scrivi", "vai", "controlla", "installa"];
    [", ", " e ", ". ", " poi "].iter().any(|taglio| testo.split(taglio).skip(1).any(|pezzo| VERBI.contains(&pezzo.trim_start_matches("e ").split([' ', ',']).next().unwrap_or_default())))
}

fn cerca_google(cosa: &str) -> Subito {
    Subito::ordine(format!("go to {}", indirizzo("https://www.google.com/search", "q", cosa)), format!("Cerco {} su Google.", cosa.trim()))
}

fn cerca_youtube(cosa: &str) -> Subito {
    Subito::ordine(
        format!("go to {}", indirizzo("https://www.youtube.com/results", "search_query", cosa)),
        format!("Cerco {} su YouTube.", cosa.trim()),
    )
}

/// `nome` come app, sito o cartella. `verbo` è "Apro" o "Torno su".
fn apri(nome: &str, verbo: &str) -> Option<Subito> {
    let nome = nome.trim().trim_end_matches('.');
    // L'app installata vince sul sito con lo stesso nome.
    let installata = crate::sistema::installata;
    if let Some((vero, detto)) = app_dette(nome).find_map(|(_, vero, detto)| Some((installata(vero)?, detto))) {
        return Some(Subito::ordine(format!("open {vero}"), format!("{verbo} {detto}.")));
    }
    if let Some((_, cartella, detto)) = CARTELLE.iter().find(|(chiave, ..)| *chiave == nome) {
        return Some(Subito { azione: Azione::Cartella(cartella), frase: format!("{verbo} {detto}.") });
    }
    let sito = SITI.iter().find(|(chiave, ..)| *chiave == nome);
    // YouTube e Google si aprono sempre nel browser.
    if !matches!(nome, "youtube" | "google" | "gmail" | "claude" | "github")
        && let Some(vero) = installata(nome)
    {
        return Some(Subito::ordine(format!("open {vero}"), format!("{verbo} {vero}.")));
    }
    if let Some((_, url, detto)) = sito {
        return Some(Subito::ordine(format!("go to {url}"), format!("{verbo} {detto}.")));
    }
    let dominio = nome.contains('.')
        && !nome.contains(' ')
        && nome.rsplit('.').next().is_some_and(|fine| (2..=12).contains(&fine.len()) && fine.chars().all(|c| c.is_ascii_alphabetic()));
    if dominio {
        let url = if nome.contains("://") { nome.to_owned() } else { format!("https://{nome}") };
        return Some(Subito::ordine(format!("go to {url}"), format!("{verbo} {}.", nome.trim_start_matches("https://"))));
    }
    None
}

/// «Metti il volume al 30 per cento».
fn volume(testo: &str) -> Option<Subito> {
    if !testo.contains("volume") && !testo.contains("audio") {
        return None;
    }
    if testo.contains("massimo") {
        return Some(Subito::ordine("volume 100", "Volume al massimo."));
    }
    let parole: Vec<&str> = testo.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect();
    if parole.len() > 9 {
        return None;
    }
    let mut numeri = parole.iter().filter_map(|p| p.parse::<u32>().ok());
    let (livello, None) = (numeri.next().filter(|n| *n <= 100)?, numeri.next()) else { return None };
    Some(Subito::ordine(format!("volume {livello}"), format!("Volume al {livello}.")))
}

fn aspetto(testo: &str) -> Option<Subito> {
    let scura = ["modalita scura", "tema scuro", "dark mode", "modalita notte"].iter().any(|m| testo.contains(m));
    let chiara = ["modalita chiara", "tema chiaro", "light mode", "modalita giorno"].iter().any(|m| testo.contains(m));
    if testo.split(' ').count() > 7 || scura == chiara {
        return None;
    }
    let spegne = ["togli", "disattiva", "spegni", "leva"].iter().any(|v| testo.split(' ').any(|p| p == *v));
    Some(if scura != spegne { Subito::ordine("dark mode on", "Passo al tema scuro.") } else { Subito::ordine("dark mode off", "Passo al tema chiaro.") })
}

/// «Apri YouTube e cerca le ricette di Benedetta», «Apri Chrome e vai su LinkedIn».
fn due_passi(testo: &str) -> Option<Subito> {
    let (prima, dopo) = testo.split_once(", ").filter(|(prima, _)| command(prima).is_some())
        .or_else(|| testo.split_once(" e ")).or_else(|| testo.split_once(" ed "))?;
    let prima = command(prima)?;
    let dove = prima.strip_prefix("open ").or_else(|| prima.strip_prefix("go back to "))?;
    let dopo = dopo.trim();
    let dopo = dopo.strip_prefix("poi ").unwrap_or(dopo);
    let cosa = |verbi: &[&str]| {
        verbi.iter().filter_map(|v| dopo.strip_prefix(v)).filter_map(|r| r.strip_prefix(' ')).min_by_key(|r| r.len())
            .map(str::trim).filter(|r| r.len() >= 2 && ![" e poi ", " e apri", " e clicca", " e fammi", " e fai ", " e metti", " e avvia", " e guarda", " e riproduci"].iter().any(|v| r.contains(v)))
    };
    let cercato = cosa(&["cerca", "cercami", "cerca un video su", "cerca un video di", "cerca i video di", "cerca video di", "fai una ricerca su"]);
    match dove {
        "youtube" => {
            if let Some(cosa) = cercato {
                return Some(cerca_youtube(cosa));
            }
            cosa(&["metti", "mettimi", "fammi sentire", "fammi ascoltare", "riproduci", "fai partire"]).map(metti)
        }
        "google" | "chrome" | "google chrome" | "browser" | "safari" => {
            if let Some(cosa) = cercato {
                return Some(match cosa.strip_suffix(" su youtube") {
                    Some(cosa) => cerca_youtube(cosa),
                    None => cerca_google(cosa.strip_suffix(" su google").unwrap_or(cosa)),
                });
            }
            let nome = command(dopo)?;
            let nome = nome.strip_prefix("open ")?;
            SITI.iter().any(|(chiave, ..)| *chiave == nome).then(|| apri(nome, "Apro")).flatten().or_else(|| nome.contains('.').then(|| apri(nome, "Apro")).flatten())
        }
        _ => None,
    }
}

fn metti(cosa: &str) -> Subito {
    Subito::ordine(format!("play {cosa} on YouTube"), format!("Metto {cosa} su YouTube."))
}

/// L'azione di una frase completa, quando si capisce senza un modello.
pub fn subito(detto: &str) -> Option<Subito> {
    let testo = fold(detto);
    let testo = testo.trim().trim_end_matches(['.', '!', '?', ',']).trim();
    let semplice = plain(detto);
    if let Some(trovato) = volume(&semplice).or_else(|| aspetto(&semplice)) {
        return Some(trovato);
    }
    let senza_nome = ["ultron", "ok", "allora", "senti", "ehi", "hey"].iter().fold(testo, |t, nome| {
        t.strip_prefix(nome).map_or(t, |r| r.trim_start_matches([',', ' ']))
    });
    if ["vai agli shorts", "vai agli short", "via gli shorts", "via gli short", "apri gli shorts", "apri gli short", "apri shorts", "vai su shorts", "vai sugli shorts", "apri youtube shorts", "vai su youtube shorts", "vai agli shorts di youtube", "metti gli shorts", "fammi vedere gli shorts"].contains(&plain(senza_nome).as_str()) {
        return Some(Subito::ordine("go to https://www.youtube.com/shorts", "Apro gli Shorts."));
    }
    // Prima dei comandi, che non guardano la virgola: «Vai su YouTube, cerca» diventava un nome solo.
    if senza_nome.contains(", ") && let Some(trovato) = due_passi(senza_nome) {
        return Some(trovato);
    }
    let Some(inglese) = command(detto) else {
        return due_passi(senza_nome).or_else(|| {
            // «Cerca il meteo di domani»: senza un posto detto è Google.
            let cosa = ["cercami su google", "cerca su google", "cercami", "cerca"].iter().find_map(|v| senza_nome.strip_prefix(v)?.strip_prefix(' '))?;
            let nel_mac = ["file", "cartella", "documento", "mail", "messaggio", "chat", "nota", "note", "contatto", "foto", "qui", "nella pagina", "pagina", "email", "posta", "impegni", "impegno", "appuntamento", "appuntamenti", "calendario", "agenda", "riunione", "riunioni", "call", "whatsapp", "drive", "gmail", "amazon", "linkedin", "spotify"];
            let parole: Vec<&str> = cosa.split(' ').collect();
            (parole.len() >= 2 && parole.len() <= 12 && !parole.iter().any(|p| nel_mac.contains(&senza_articolo(p))) && !cosa.contains(" e ") && !ha_un_seguito(testo)).then(|| cerca_google(cosa))
        });
    };
    if let Some((_, ordine, frase)) = FISSI.iter().find(|(chiave, ..)| *chiave == inglese) {
        return Some(Subito::ordine(*ordine, *frase));
    }
    if inglese.starts_with("search ") && ha_un_seguito(testo) {
        return None;
    }
    if let Some(cosa) = inglese.strip_prefix("search google for ") {
        return Some(cerca_google(cosa));
    }
    if let Some(cosa) = inglese.strip_prefix("search youtube for ") {
        return Some(cerca_youtube(cosa));
    }
    if let Some(cosa) = inglese.strip_prefix("play ").and_then(|r| r.strip_suffix(" on youtube")) {
        return Some(metti(cosa));
    }
    if let Some(chi) = inglese.strip_prefix("open chat ") {
        return Some(Subito::ordine(
            format!("{CHAT_WHATSAPP} \"{chi}\". Use the search field of WhatsApp if the chat is not visible. Do not write or send anything."),
            format!("Apro la chat con {}.", maiuscole(chi)),
        ));
    }
    if let Some(nome) = inglese.strip_prefix("go back to ") {
        return apri(nome, "Torno su");
    }
    if let Some(nome) = inglese.strip_prefix("open ") {
        return apri(nome, "Apro");
    }
    if let Some(cosa) = inglese.strip_prefix("click ") {
        return Some(Subito::ordine(format!("Click {cosa}"), "Clicco.".to_owned()));
    }
    None
}

/// Il verso che si fa mentre si pensa, quando la risposta non è ancora arrivata.
pub const RIEMPITIVI: [&str; 6] = ["Mmh...", "Allora...", "Mmh, vediamo...", "[pensieroso] Eh, allora...", "Dunque...", "[pensieroso] Mmh, fammi pensare..."];

/// La frase com'è scritta a schermo: senza le indicazioni per la voce, tipo «[sospiro]».
pub fn senza_regia(testo: &str) -> String {
    let (mut dentro, mut pulita) = (0u8, String::with_capacity(testo.len()));
    for c in testo.chars() {
        match c {
            '[' => dentro += 1,
            ']' if dentro > 0 => dentro -= 1,
            _ if dentro == 0 => pulita.push(c),
            _ => {}
        }
    }
    pulita.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Le frasi che si ripetono ogni giorno.
pub fn frasi_fisse() -> Vec<String> {
    let mut frasi: Vec<String> = FISSI.iter().map(|(_, _, frase)| (*frase).to_owned()).collect();
    frasi.extend(["chrome", "whatsapp", "note", "calendario", "finder", "spotify", "youtube", "google", "gmail", "chatgpt", "claude", "linkedin", "fish audio", "vs code"]
        .iter().filter_map(|nome| apri(nome, "Apro")).map(|s| s.frase));
    frasi.extend(CARTELLE.iter().map(|(_, _, nome)| format!("Apro {nome}.")));
    frasi.extend((1..=5).map(apro_il_video));
    frasi.extend(["Clicco.", "Guardo.", "Cerco nelle note.", "Ci sono.", "Va bene, non lo faccio.", "Non ci sono riuscito.",
        "Guardo la posta.", "Guardo il calendario.", "Me lo segno.", "Non lo trovo sullo schermo.", "Ho mosso qualcosa ma non riesco a confermarlo. Dai un'occhiata.", SENZA_RETE, ACCESSO, MOUSE, SCRITTA, "Vado ai commenti.", "Leggo i commenti.", "Non vedo commenti in questa pagina.", "È già in pausa.", "Sta già andando.", "Mandata.", "Non vedo una risposta pronta da mandare.", "Fatto.", "Le chiudo.", "Non ho capito. Me lo ridici?", "Apro i download.", "Parlo più piano.", "Parlo più forte.", "Chiudo la finestra.", "Guardo i download.", "Mi ci metto.", "Cerco nelle note, un attimo."].map(String::from));
    frasi.extend(RIEMPITIVI.map(String::from));
    frasi.extend(RISATE.map(String::from));
    // Le conferme più comuni: la domanda deve arrivare subito.
    frasi.extend(["Invia", "Pubblica", "Elimina", "Acquista", "Acquista ora", "Conferma", "Prenota", "Paga", "Condividi", "Rispondi"].map(domanda));
    frasi.push("Procedo?".into());
    frasi.sort();
    frasi.dedup();
    frasi
}

fn maiuscole(nome: &str) -> String {
    nome.split(' ').map(|p| {
        let mut c = p.chars();
        c.next().map(|p| p.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    }).collect::<Vec<_>>().join(" ")
}

/// Sì o no a una conferma. `None` quando è un'altra richiesta.
pub fn risposta(detto: &str) -> Option<bool> {
    let testo = plain(detto).replace("in via", "invia");
    let testo = testo.strip_prefix("va bene ").map_or(testo.clone(), |resto| format!("si {resto}"));
    let si = ["si", "ok", "okay", "certo", "va bene", "conferma", "confermo", "procedi", "vai", "manda", "mandala", "mandalo", "invia", "inviala", "invialo", "si inviala", "si invialo", "si mandala", "si mandalo", "fallo", "si vai", "si procedi",
        "si grazie", "si dai", "ok vai", "si si", "si manda", "si invia", "vai pure", "daccordo", "si conferma", "si confermo", "si certo", "ok procedi", "esatto", "perfetto"];
    let no = ["no", "annulla", "no a nulla", "no no", "no grazie", "no annulla", "fermati", "ferma", "stop", "lascia stare", "lascia perdere", "non farlo", "no aspetta", "aspetta", "ma no", "no fermati", "no lascia stare"];
    // «Ok, aspetta» e «Certo che no» sono dei no, comunque comincino.
    let parole: Vec<&str> = testo.split(' ').collect();
    let nega = parole.len() <= 5 && parole.iter().any(|p| ["no", "non", "annulla", "aspetta", "ferma", "fermati", "fermo", "stop", "lascia"].contains(p));
    // «Sì, mandalo pure», «Ok, vai, premi»: un sì seguito solo da parole che lo confermano.
    let conferme = ["si", "ok", "okay", "certo", "procedi", "vai", "manda", "mandala", "mandalo", "invia", "inviala", "invialo", "fallo", "falla", "premi", "premilo", "clicca", "pure", "dai", "grazie", "daccordo", "confermo", "perfetto", "avanti",
        "apri", "aprila", "aprilo", "aprile", "chiudi", "chiudila", "chiudile", "chiudilo", "scarica", "scaricalo", "scaricala", "tutte", "tutto"];
    let composto = ["si", "ok", "okay", "certo", "daccordo", "perfetto"].contains(&parole[0]) && parole.len() <= 9 && parole.iter().all(|p| conferme.contains(p));
    if composto || si.contains(&testo.as_str()) {
        Some(true)
    } else if nega || no.contains(&testo.as_str()) {
        Some(false)
    } else {
        None
    }
}

/// La conferma da chiedere, dal nome che il motore dà all'azione.
pub fn domanda(etichetta: &str) -> String {
    let etichetta = etichetta.trim();
    if etichetta.eq_ignore_ascii_case("press enter") || etichetta.eq_ignore_ascii_case("press return") {
        return "Premo Invio?".into();
    }
    // Il «Rispondi» che apre il riquadro non chiede niente: se arriva qui è quello che manda.
    if ["rispondi", "reply"].contains(&etichetta.to_lowercase().as_str()) {
        return "Mando la risposta?".into();
    }
    let (verbo, cosa, coda) = if let Some(campo) = etichetta.strip_prefix("Type in ") {
        match campo.strip_suffix(" and press Enter") {
            Some(campo) => ("Scrivo in", campo, " e mando"),
            None => ("Scrivo in", campo, ""),
        }
    } else if let Some(resto) = etichetta.strip_prefix("Double click ") {
        ("Premo due volte", resto, "")
    } else if let Some(resto) = etichetta.strip_prefix("Drag ") {
        ("Sposto", resto, "")
    } else if let Some(resto) = etichetta.strip_prefix("Open ") {
        ("Apro", resto, "")
    } else if etichetta.starts_with("Shortcut ") {
        ("", "", "")
    } else {
        ("Premo", etichetta, "")
    };
    if cosa.is_empty() || cosa.chars().count() > 40 { "Procedo?".into() } else { format!("{verbo} {cosa}{coda}?") }
}

/// Un passo che paga, cancella, manda o dà un comando al Terminale, con la frase per quando nessuno l'ha
/// chiesto. Il resto parte senza guardare altro. `sito` è l'indirizzo della pagina davanti.
pub fn delicato(etichetta: &str, passo: &str, app: &str, sito: &str) -> Option<&'static str> {
    const PAGA: &str = "Qui si paga e non me l'hai chiesto, quindi mi fermo.";
    const TOGLIE: &str = "Qui si cancella qualcosa e non me l'hai chiesto, quindi mi fermo.";
    const MANDA: &str = "Qui parte un messaggio e non me l'hai chiesto, quindi mi fermo.";
    const PERMETTE: &str = "Qui si dà un permesso o si conferma qualcosa e non me l'hai chiesto, quindi mi fermo.";
    const COMANDA: &str = "Qui parte un comando nel Terminale e non me l'hai chiesto, quindi mi fermo.";
    let app = app.to_lowercase();
    let e = |v: &[&str]| v.iter().any(|n| app.contains(n));
    let basso = etichetta.to_lowercase();
    let invio = basso.ends_with(" and press enter") || ["shortcut enter", "shortcut return", "press enter", "press return"].contains(&basso.as_str()) || passo.starts_with("Press Enter");
    let scrive = basso.starts_with("type in ");
    if e(&["terminal", "iterm", "warp", "ghostty", "kitty", "hyper", "alacritty", "wezterm", "powershell", "pwsh", "command prompt", "prompt dei comandi"]) && (invio || scrive || basso == "shortcut paste") || invio && (e(&["cursor", "windsurf", "zed", "visual studio"]) || app == "code") {
        return Some(COMANDA);
    }
    if invio {
        let posta = e(&["whatsapp", "messaggi", "messages", "telegram", "slack", "discord", "teams", "mail", "outlook", "signal", "messenger", "skype", "spark", "superhuman", "thunderbird", "beeper"])
            || ["whatsapp.", "telegram.", "mail.", "outlook.", "slack.com", "discord.com", "messenger.com", "facebook.com", "instagram.com", "linkedin.com", "//x.com", "twitter.com", "teams.", "tiktok.com", "threads."].iter().any(|n| sito.contains(n));
        return posta.then_some(MANDA);
    }
    // Un testo lasciato in un campo non fa partire niente.
    if scrive || ["ordina per", "posta in arrivo", "posta inviata", "cancella ricerca", "cancella testo", "sort by"].iter().any(|v| basso.contains(v)) {
        return None;
    }
    let nome = plain(etichetta);
    let ha = |v: &[&str]| nome.split(' ').any(|p| v.contains(&p));
    if ha(&["paga", "pagare", "pagamento", "acquista", "acquistare", "acquisto", "lacquisto", "compra", "compralo", "comprala", "ordina", "ordine", "lordine", "abbonati", "abbonamento", "prenota", "prenotazione", "bonifico", "trasferisci", "dona", "checkout", "buy", "pay", "payment", "purchase", "order", "subscribe", "book", "transfer", "donate"]) {
        Some(PAGA)
    } else if ha(&["elimina", "eliminare", "cancella", "cancellare", "rimuovi", "svuota", "disinstalla", "cestino", "cestina", "formatta", "disattiva", "archivia", "ripristina", "azzera", "delete", "remove", "erase", "uninstall", "trash", "wipe", "deactivate", "discard", "archive", "reset"]) {
        Some(TOGLIE)
    } else if ha(&["invia", "invialo", "inviala", "inoltra", "spedisci", "manda", "pubblica", "posta", "post", "commenta", "rispondi", "condividi", "invita", "chiama", "videochiama", "firma", "send", "publish", "forward", "tweet", "reply", "submit", "share", "invite", "call", "sign"]) {
        Some(MANDA)
    } else if nome.split(' ').count() <= 5 // Un pulsante: in un titolo lungo «installa» e «run» sono solo parole.
        && ha(&["conferma", "confermo", "confirm", "autorizza", "authorize", "authorise", "consenti", "allow", "approva", "approve", "installa", "install", "esegui", "run"])
        // Le scelte sui cookie e il pulsante che nega non danno niente a nessuno.
        && !ha(&["non", "don", "dont", "cookie", "cookies", "scelte", "preferenze", "choices", "preferences"])
    {
        Some(PERMETTE)
    } else {
        None
    }
}

/// «open Pippobaudo», quando un'app con quel nome non c'è.
pub fn app_che_manca(ordine: &str) -> Option<&str> {
    let nome = ordine.strip_prefix("open ").or_else(|| ordine.strip_prefix("Open "))?.trim();
    let nome = nome.strip_prefix("app ").unwrap_or(nome).trim_matches(['"', '.']);
    let uno = !nome.is_empty() && nome.split(' ').count() <= 3 && !nome.contains(['.', '"', ',', '/', ':']) && !nome.starts_with("the ") && !nome.contains(" and ");
    (uno && crate::sistema::installata(nome).is_none()).then_some(nome)
}

const NUMERI: [&str; 10] = ["primo", "secondo", "terzo", "quarto", "quinto", "sesto", "settimo", "ottavo", "nono", "decimo"];

const INGLESI: [&str; 10] = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"];

/// La richiesta chiede di dire qualcosa, oltre a farlo.
pub fn vuole_una_risposta(testo: &str) -> bool {
    plain(testo).split(' ').any(|p| ["dimmi", "dirmi", "dici", "dica", "leggimi", "leggermi", "raccontami", "riassumi", "riassumimi", "spiegami", "elencami"].contains(&p))
}

/// «Clicchi», «cliccare», «cerchi»: la stessa richiesta detta in un altro modo.
fn verbo(parola: &str) -> &str {
    match parola {
        "cerchi" | "cercare" | "cercami" | "cercarmi" | "trova" | "trovami" | "trovi" | "trovare" => "cerca",
        "apra" | "apre" | "abri" | "aprire" | "aprimi" | "aprirmi" | "riapri" => "apri",
        "clicchi" | "cliccare" | "cliccami" | "premi" | "premere" => "clicca",
        "metta" | "mette" | "mettere" | "mettimi" | "mettermi" => "metti",
        "vada" | "andare" => "vai",
        "fammi" | "fai" | "farmi" | "fare" => "fai",
        "guardare" | "guardiamo" | "vede" | "vedi" | "veda" | "vedere" | "vediamo" | "mostrami" | "mostrarmi" => "guarda",
        "avviare" | "riproduci" | "riprodurre" => "avvia",
        "selezionare" | "seleziona" | "scegli" | "scegliere" | "prendi" => "scegli",
        altro => altro,
    }
}

/// Toglie quello che si dice prima della richiesta e mette il verbo all'imperativo.
fn diretta(testo: &str) -> String {
    let mut parole: Vec<&str> = testo.split(' ').filter(|p| !p.is_empty()).collect();
    while parole.len() > 1 && ["ciao", "ultron", "ehi", "hey", "ok", "senti", "allora", "poi", "dopo", "adesso", "ora", "puoi", "potresti", "vorrei", "voglio", "mi", "e", "quindi"].contains(&parole[0].trim_end_matches(',')) {
        parole.remove(0);
    }
    if let Some(primo) = parole.first_mut() {
        *primo = verbo(primo);
    }
    parole.join(" ")
}

/// «Clicca sul terzo video che esce»: il numero e quello che c'è dopo la parola «video».
/// Senza la parola «video» serve comunque un verbo: «mettimi il primo».
fn quale_video(detto: &str) -> Option<(usize, bool, String)> {
    let testo = diretta(&plain(detto));
    let mut parole: Vec<&str> = testo.split(' ').collect();
    // «Fammi partire la prima»: una partita, una canzone. Senza «la» davanti è un avverbio.
    for i in 1..parole.len() {
        if parole[i - 1] == "la" && let Some(n) = ["prima", "seconda", "terza", "quarta", "quinta"].iter().position(|f| *f == parole[i])
            && parole.get(i + 1).is_none_or(|p| ["che", "della", "canzone", "partita", "clip"].contains(p))
        {
            parole[i] = NUMERI[n];
            if parole.get(i + 1).is_some_and(|p| ["canzone", "partita", "clip"].contains(p)) {
                parole[i + 1] = "risultato";
            }
        }
    }
    let dove = parole.iter().position(|p| NUMERI.contains(p))?;
    let chiede = ["apri", "clicca", "metti", "fai", "guarda", "avvia", "scegli", "vai"].contains(&parole[0]);
    if !chiede || dove > 5 || parole.contains(&"non") || parole[..dove].iter().any(|p| ["canale", "commento", "scheda"].contains(p)) {
        return None;
    }
    let numero = NUMERI.iter().position(|n| *n == parole[dove])? + 1;
    let dopo = &parole[dove + 1..];
    match dopo.first() {
        None => Some((numero, false, String::new())),
        Some(&("video" | "filmato")) => Some((numero, true, dopo[1..].join(" "))),
        Some(&"risultato") => Some((numero, false, dopo[1..].join(" "))),
        Some(&("che" | "della" | "dei" | "per")) => Some((numero, false, dopo.join(" "))),
        _ => None,
    }
}

const CODE: &[&str] = &["", "della lista", "dell elenco", "della pagina", "in alto", "in basso", "che vedi", "per favore", "della ricerca", "dei risultati", "che trovi", "che esce", "che compare",
    "che ti esce", "che ti compare", "che c e", "che viene fuori", "che appare", "nella lista", "nella pagina", "che trovi li", "grazie", "di youtube", "su youtube"];

/// «Apri il terzo video»: il numero, contato dall'alto.
pub fn numero_del_video(detto: &str) -> Option<usize> {
    quale_video(detto).filter(|(_, video, coda)| *video && CODE.contains(&coda.as_str())).map(|(numero, ..)| numero)
}

/// «Cerca Fish Audio su YouTube e apri il secondo video»: la pagina da aprire e il numero.
pub fn cerca_e_apri(detto: &str) -> Option<(Subito, usize)> {
    let testo = fold(detto);
    let testo = testo.trim().trim_end_matches(['.', '!', '?']);
    // «Il terzo video che esce cercando Alberto Angela», «il primo video di Mina su YouTube».
    if let Some((prima, cosa)) = testo.split_once(" cercando ")
        && let Some((numero, true, _)) = quale_video(prima)
    {
        return Some((cerca_youtube(cosa.trim_end_matches(" su youtube")), numero));
    }
    if let Some((numero, true, coda)) = quale_video(testo)
        && let Some(cosa) = coda.strip_suffix(" su youtube").and_then(|c| ["di ", "su ", "sui ", "sul ", "sulla ", "sulle "].iter().find_map(|v| c.strip_prefix(v)))
    {
        return Some((cerca_youtube(cosa), numero));
    }
    // Si prova a dividere dove la frase cambia richiesta, partendo dalla fine.
    let mut tagli: Vec<(usize, usize)> = [" e poi ", ", poi ", " poi ", ", e ", " e ", ", "].iter().flat_map(|v| testo.match_indices(v).map(|(i, v)| (i, i + v.len()))).collect();
    tagli.sort_by(|a, b| b.cmp(a));
    tagli.iter().find_map(|(fine, inizio)| {
        let (numero, video, coda) = quale_video(&testo[*inizio..])?;
        let prima = diretta(testo[..*fine].trim_end_matches([',', ' ']));
        let pagina = subito(&prima).filter(|p| matches!(&p.azione, Azione::Ordine(o) if o.starts_with("go to https://www.youtube.com/"))).or_else(|| {
            // «Su YouTube cercami un tutorial»: il posto è detto da qualche parte e la ricerca comincia dal verbo.
            let parole: Vec<&str> = prima.split(' ').collect();
            if parole.contains(&"youtube") && let Some(i) = parole.iter().position(|p| verbo(p) == "cerca") {
                let cosa = parole[i + 1..].join(" ").replace(" su youtube", "");
                let cosa = cosa.trim_start_matches("su youtube ").trim();
                return (cosa.len() >= 2).then(|| cerca_youtube(cosa));
            }
            // «Vai su YouTube, trova un documentario», oppure «Cerca Mina e apri il primo video».
            let due = [", ", " e "].iter().find_map(|v| prima.split_once(v)).filter(|(a, _)| a.contains("youtube"));
            let cosa = diretta(due.map_or(prima.as_str(), |(_, b)| b));
            let cosa = cosa.strip_prefix("cerca ")?.trim_end_matches(" su youtube").trim();
            (video || due.is_some()).then(|| cerca_youtube(cosa))
        })?;
        // «Vai su YouTube e apri il primo video di Lucio Battisti».
        match ["di ", "su ", "sui ", "sul "].iter().find_map(|v| coda.strip_prefix(v)).filter(|_| video && !CODE.contains(&coda.as_str())) {
            Some(cosa) => Some((cerca_youtube(cosa), numero)),
            None => CODE.contains(&coda.as_str()).then_some((pagina, numero)),
        }
    })
}

/// Lo stesso, nell'ordine che scrive il modello: «go to https://… and open the third video result».
/// Senza un indirizzo la pagina è quella davanti.
pub fn ordine_e_video(ordine: &str) -> Option<(Option<String>, usize)> {
    // La forma chiesta al modello: youtube "tutorial di chitarra" open video 3.
    let basso = ordine.to_lowercase();
    if basso.contains("youtube") && !basso.starts_with("go to ") {
        let cosa = ordine.split('"').nth(1).map(str::to_owned).or_else(|| {
            let da = basso.find(" for ")? + 5;
            let resto = &basso[da..];
            let fine = [" on youtube", ", then", " and open", " and play", ", open"].iter().filter_map(|v| resto.find(v)).min()?;
            Some(resto[..fine].to_owned())
        })?;
        let fuori = ordine.split('"').step_by(2).collect::<Vec<_>>().join(" ").to_lowercase();
        let parole: Vec<&str> = fuori.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect();
        let numero = parole.windows(2).find_map(|p| {
            let conta = INGLESI.iter().position(|n| *n == p[0]).map(|n| n + 1).filter(|_| ["video", "result", "one"].contains(&p[1]));
            conta.or_else(|| (p[0] == "video").then(|| p[1].parse().ok()).flatten())
        })?;
        let Azione::Ordine(vai) = cerca_youtube(cosa.trim().to_lowercase().as_str()).azione else { return None };
        return (1..=20).contains(&numero).then_some((Some(vai), numero));
    }
    let basso = basso.strip_prefix("on the current page, ").unwrap_or(&basso);
    let basso = basso.strip_prefix("scroll down and ").unwrap_or(basso);
    let (vai, resto) = match basso.starts_with("go to https://www.youtube.com/") {
        true => { let fine = basso.find(" and ")?; (Some(ordine[..fine].to_owned()), &basso[fine + 5..]) }
        false => (None, basso),
    };
    if resto.contains('"') {
        return None;
    }
    let parole: Vec<&str> = resto.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty() && *p != "then" && *p != "the").collect();
    let ["open" | "click" | "play" | "watch", altre @ ..] = parole.as_slice() else { return None };
    let altre = altre.strip_prefix(&["on"]).unwrap_or(altre);
    let numero = INGLESI.iter().position(|n| altre.first() == Some(n))? + 1;
    (altre.get(1) == Some(&"video") && !resto.contains(". ")).then_some((vai, numero))
}

/// «Scrivi vulcani nella casella di ricerca e premi invio»: che cosa cercare nel sito davanti.
pub fn nella_ricerca(detto: &str) -> Option<String> {
    let testo = fold(detto);
    let testo = diretta(testo.trim().trim_end_matches(['.', '!', '?']));
    let resto = ["scrivi ", "scrivere ", "digita ", "inserisci ", "cerca ", "metti "].iter().find_map(|v| testo.strip_prefix(v))?;
    let (cosa, dove) = [" nella casella", " nella barra", " nel campo", " sulla barra", " nel box"].iter().find_map(|v| resto.split_once(v))?;
    let dove = plain(dove);
    let cerca = testo.starts_with("cerca ") || [" invio", " cerca", " avvia la ricerca"].iter().any(|v| dove.ends_with(v) && dove.len() > v.len() + 8);
    (["di ricerca", "della ricerca", "cerca", "ricerca", "in alto"].iter().any(|v| dove.starts_with(v)) && cerca && cosa.trim().len() >= 2).then(|| cosa.trim().trim_matches(['«', '»', '"']).to_owned())
}

/// La ricerca nel sito che è davanti, quando lo si conosce.
pub fn cerca_qui(indirizzo: &str, cosa: &str) -> Option<Subito> {
    if indirizzo.contains("://www.youtube.com/") { Some(cerca_youtube(cosa)) } else if indirizzo.contains("://www.google.com/") || indirizzo.contains("://www.google.it/") { Some(cerca_google(cosa)) } else { None }
}

/// Una ricerca da fare dentro il sito, non su Google.
#[derive(Debug, Clone, PartialEq)]
pub enum NelSito {
    /// Il sito ha un indirizzo per cercare.
    Vai(Subito),
    /// Si cerca con il suo pulsante: che cosa e dove.
    ConIlPulsante(String, &'static str),
}

/// «Cerca Mario Rossi» mentre si guarda Instagram, «cerca Rossi su LinkedIn»: si cerca lì.
pub fn cerca_nel_sito(detto: &str, indirizzo_davanti: &str) -> Option<NelSito> {
    const SITI: &[(&str, &str)] = &[(" su instagram", "Instagram"), (" su linkedin", "LinkedIn"), (" su facebook", "Facebook"), (" su tiktok", "TikTok"), (" su tik tok", "TikTok"), (" su twitter", "X"), (" su x", "X")];
    const DEL_WEB: &[&str] = &["meteo", "prezzo", "prezzi", "notizie", "orari", "orario", "voli", "volo", "treni", "treno", "hotel", "ristorante", "ristoranti", "ricetta", "ricette", "significato", "traduzione", "farmacia", "file", "cartella", "chat", "messaggio", "messaggi", "mail", "email", "note", "nota", "come", "quando", "quanto", "quanti", "perche", "dove"];
    let intero = diretta(&plain(detto));
    if sul_web(detto) || ha_un_seguito(&fold(detto)) || intero.contains(" e ") {
        return None;
    }
    let testo = intero.strip_suffix(" per favore").or_else(|| intero.strip_suffix(" grazie")).unwrap_or(&intero);
    let mut cosa = ["cercami ", "cerca ", "cercare ", "cerchi ", "cerchiamo "].iter().find_map(|v| testo.strip_prefix(v))?.trim();
    let mut detto_dove = None;
    let mut profilo = false;
    // «Cerca su Instagram Mario Rossi».
    if let Some((resto, dove)) = SITI.iter().find_map(|(coda, dove)| Some((cosa.strip_prefix(coda.trim_start())?.strip_prefix(' ')?, *dove))) {
        (cosa, detto_dove) = (resto, Some(dove));
    }
    // Le code vengono in tutti gli ordini: «come profilo su Instagram», «su Instagram come profilo».
    for _ in 0..2 {
        if let Some((resto, dove)) = SITI.iter().find_map(|(coda, dove)| Some((cosa.strip_suffix(coda)?, *dove))) {
            (cosa, detto_dove) = (resto, Some(dove));
        }
        if let Some(resto) = [" come profilo", " come account", " come utente", " come pagina", " qui"].iter().find_map(|c| cosa.strip_suffix(c)) {
            (cosa, profilo) = (resto, true);
        }
    }
    if let Some(resto) = ["il profilo di ", "profilo di ", "il profilo ", "l account di ", "laccount di ", "account di ", "la pagina di ", "l utente ", "lutente ", "utente "].iter().find_map(|c| cosa.strip_prefix(c)) {
        (cosa, profilo) = (resto, true);
    }
    // «Cerca scarpe su Amazon», «cerca nella cartella»: il posto l'ha detto, ed è un altro.
    if cosa.split(' ').any(|p| ["su", "sul", "sulla", "sull", "nel", "nella", "nei", "nelle", "in", "tra", "fra"].contains(&p)) {
        return None;
    }
    let dove = detto_dove.or_else(|| altra_chat("", indirizzo_davanti).filter(|d| SITI.iter().any(|(_, s)| s == d)))?;
    let parole: Vec<&str> = cosa.split(' ').collect();
    // Senza dire dove, solo quello che ha l'aria di un nome: «cerca il meteo» resta una ricerca sul web.
    let un_nome = parole.len() <= 3 && !["il", "lo", "la", "i", "gli", "le", "un", "uno", "una", "se", "chi", "che", "qual", "quale", "questo", "questa", "questi", "queste", "quello", "quella", "meglio", "ancora", "bene", "altro", "altri", "altre", "altra", "qualcosa", "qualcuno", "tutto", "tutti", "di", "pure", "anche"].contains(&parole[0]) && !parole.iter().any(|p| DEL_WEB.contains(p));
    if cosa.len() < 2 || parole.len() > 8 || (detto_dove.is_none() && !profilo && !un_nome) {
        return None;
    }
    let base = match dove {
        "LinkedIn" => ("https://www.linkedin.com/search/results/all/", "keywords"),
        "X" => ("https://x.com/search", "q"),
        "TikTok" => ("https://www.tiktok.com/search", "q"),
        "Facebook" => ("https://www.facebook.com/search/top", "q"),
        _ => return Some(NelSito::ConIlPulsante(cosa.to_owned(), dove)),
    };
    Some(NelSito::Vai(Subito::ordine(format!("go to {}", indirizzo(base.0, base.1, cosa)), format!("Cerco {cosa} su {dove}."))))
}

/// «Vai sui commenti», «Fammi vedere i commenti del video».
pub fn ai_commenti(detto: &str) -> bool {
    let testo = diretta(&plain(detto));
    let parole: Vec<&str> = testo.split(' ').collect();
    let coda = testo.split_once("comment").map_or("", |(_, c)| c.trim_start_matches(char::is_alphabetic).trim());
    parole.len() <= 9 && ["vai", "scorri", "scendi", "portami", "apri", "guarda", "fai", "torna", "arriva"].contains(&parole[0])
        && parole.iter().any(|p| ["commenti", "commento"].contains(p)) && !testo.contains(" primo ") && !testo.contains(" secondo ")
        && ["", "del video", "di questo video", "di youtube", "sotto", "sotto al video", "sotto il video", "qui sotto", "per favore", "grazie", "in basso"].contains(&coda)
}

/// «Prepara una risposta a Marco senza mandarla», «Rispondi al primo commento». Vero quando va anche
/// mandata, dopo aver chiesto conferma.
pub fn risposta_a_un_commento(detto: &str) -> Option<bool> {
    let testo = plain(detto);
    let parole: Vec<&str> = testo.split(' ').collect();
    let ha = |elenco: &[&str]| parole.iter().any(|p| elenco.contains(p));
    let chiede = ["qual", "quale", "cosa", "che", "chi", "come", "perche", "quando", "quanti", "quante", "ha", "hanno", "ce", "ci", "leggi", "leggimi"].contains(&parole[0]);
    if chiede || !ha(&["rispondi", "rispondigli", "rispondile", "rispondiamo", "rispondere", "rispondergli", "risponda", "risposta", "replica", "replicare"])
        || ha(&["mail", "email", "whatsapp", "messaggio", "telegram", "chat"]) || manda_la_risposta(detto)
    {
        return None;
    }
    // «Senza mandarla» e «non la inviare» fermano l'invio. «Che non sono d'accordo» è la risposta.
    let fermo = (0..parole.len()).any(|i| ["senza", "non"].contains(&parole[i]) && parole[i + 1..].iter().take(2).any(|p| ["mand", "invi", "pubblic"].iter().any(|v| p.starts_with(v))));
    // «E quindi risposta»: senza un verbo non si pubblica niente.
    let inizi = ["rispond", "replic", "prepar", "scriv", "gener", "crea", "invent", "manda", "invia", "pubblic", "metti", "lascia", "butta", "pensa", "trova"];
    let interi = ["fa", "fai", "fammi", "fare", "facciamo", "da", "dai", "dagli", "dalle", "voglio", "vorrei", "serve"];
    if !parole.iter().any(|p| interi.contains(p) || inizi.iter().any(|v| p.starts_with(v))) {
        return None;
    }
    let bozza = fermo || ha(&["bozza"]) || (!parole[0].starts_with("rispond") && parole.iter().any(|p| ["prepar", "scriv", "gener", "crea", "invent"].iter().any(|v| p.starts_with(v))));
    let poi = [" e mandala", " e inviala", " e pubblicala", " poi mandala", " poi inviala", " poi pubblicala"].iter().any(|c| testo.contains(c));
    Some(!bozza || poi)
}

/// Il commento a cui mettere «Mi piace».
#[derive(Clone, Debug, PartialEq)]
pub enum QualeCommento {
    /// Contato dall'alto, fra quelli in vista.
    Numero(usize),
    Ultimo,
    /// La persona nominata e, se l'ha detto, quale dei commenti in vista.
    Nome(String, Option<usize>),
    /// «Mettigli mi piace»: quello di cui si sta parlando.
    Stesso,
}

/// «Metti mi piace al secondo commento», «Lascia un like a Davide», «Rispondi a Davide e mettigli mi piace».
pub fn mi_piace_al_commento(detto: &str) -> Option<QualeCommento> {
    let testo = plain(detto).replace("mipiace", "mi piace").replace("mi piaci ", "mi piace ");
    let parole: Vec<&str> = testo.split(' ').collect();
    let qui = (0..parole.len()).find(|i| ["like", "laic"].contains(&parole[*i]) || (parole[*i] == "mi" && parole.get(i + 1) == Some(&"piace")))?;
    let fine = qui + if parole[qui] == "mi" { 2 } else { 1 };
    // Il verbo sta prima, a poche parole: «mettigli anche un mi piace». «Che mi piace» dentro una risposta no.
    let verbo = (qui.saturating_sub(4)..qui).rev().find(|i| ["mett", "lasci", "aggiung", "piazz"].iter().any(|v| parole[*i].starts_with(v)) || ["dai", "dagli", "dalle", "dare", "clicca", "premi"].contains(&parole[*i]))?;
    let altro = |p: &&str| ["non", "senza", "togli", "togliere", "leva", "che", "rispondi"].contains(p);
    if parole[verbo.saturating_sub(2)..qui].iter().any(altro) {
        return None;
    }
    // Quello che c'è dopo, fino alla richiesta che segue.
    let coda: Vec<&str> = parole[fine..].iter().copied().take_while(|p| !["rispond", "scriv", "mand", "dicend", "digli", "dille"].iter().any(|v| p.starts_with(v))).collect();
    let commento = coda.iter().any(|p| p.starts_with("comment"));
    if coda.iter().any(|p| ["tutti", "ogni", "primi", "ultimi", "entrambi"].contains(p)) || (!commento && coda.iter().any(|p| ["video", "canale", "post", "foto", "reel", "canzone", "brano", "storia", "playlist", "messaggio"].contains(p))) {
        return None;
    }
    let numero = coda.iter().find_map(|p| NUMERI.iter().position(|n| n == p).map(|i| i + 1))
        .or_else(|| coda.iter().position(|p| *p == "numero").and_then(|i| coda.get(i + 1)?.parse().ok())).filter(|n| *n >= 1);
    // I nomi si riconoscono dalla maiuscola: si rileggono nella frase com'è stata trascritta.
    let intere: Vec<&str> = detto.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|p| !p.is_empty()).collect();
    let nome = intere.iter().position(|p| ["piace", "like", "mipiace"].contains(&plain(p).as_str())).and_then(|da| {
        let resto = &intere[da + 1..];
        (0..resto.len()).take(coda.len()).find(|i| ["a", "ad", "di", "da"].contains(&resto[*i]) && resto.get(i + 1).is_some_and(|n| n.chars().next().is_some_and(char::is_uppercase) && !["YouTube", "Studio"].contains(n))).map(|i| resto[i + 1].to_owned())
    });
    if let Some(nome) = nome {
        return Some(QualeCommento::Nome(nome, numero));
    }
    if commento || coda.is_empty() || numero.is_some() {
        if let Some(n) = numero {
            return Some(QualeCommento::Numero(n));
        }
        // «All'ultimo» qui è una parola sola.
        if coda.iter().any(|p| p.ends_with("ultimo")) {
            return Some(QualeCommento::Ultimo);
        }
    }
    let a_lui = ["mettigli", "mettile", "mettili", "mettiglielo", "dagli", "dalle", "lasciagli", "lasciale", "aggiungigli"].contains(&parole[verbo]);
    (commento || a_lui).then_some(QualeCommento::Stesso)
}

/// Il commento è della persona con quel nome: 2 quando è proprio quello, 1 quando gli somiglia, 0 altrimenti.
pub fn somiglia_a_chi(nome: &str, autore: &str) -> u8 {
    let frase = format!("Rispondi a {nome}");
    if nome_preciso(&frase, autore) { 2 } else { u8::from(e_di_chi_ha_detto(&frase, autore)) }
}

/// «Mandala», «Ok, pubblica la risposta»: riguarda la risposta già scritta.
pub fn manda_la_risposta(detto: &str) -> bool {
    let testo = diretta(&plain(detto));
    let testo = ["va bene ", "si ", "perfetto "].iter().fold(testo.as_str(), |t, capo| t.strip_prefix(capo).unwrap_or(t));
    let testo = [" pure", " adesso", " ora", " grazie", " per favore"].iter().fold(testo, |t, coda| t.strip_suffix(coda).unwrap_or(t));
    ["mandala", "inviala", "pubblicala", "manda", "invia", "pubblica", "mandare", "inviarla", "mandarla", "pubblicarla"].iter()
        .any(|v| testo == *v || testo == format!("{v} la risposta") || testo == format!("{v} il commento"))
}

/// Quello che scrive il modello: `reply to comment 2 "testo"`.
pub fn ordine_di_risposta(ordine: &str) -> Option<(usize, String)> {
    let (numero, resto) = ordine.trim().strip_prefix("reply to comment ")?.split_once(' ')?;
    let testo = resto.trim().strip_prefix(['"', '“', '«'])?.strip_suffix(['"', '”', '»'])?;
    // Il motore riconosce il testo dalle virgolette: dentro diventano apostrofi.
    let testo = testo.replace(['"', '“', '”'], "'").replace(" — ", ", ").replace(" – ", ", ");
    let testo = testo.split_whitespace().collect::<Vec<_>>().join(" ");
    Some((numero.trim_end_matches([':', ',', '.']).parse().ok()?, testo)).filter(|(n, t)| *n >= 1 && !t.is_empty())
}

/// «@Marco-s3h» detto a voce: Marco.
pub fn nome_parlato(autore: &str) -> &str {
    let nome = autore.trim_start_matches('@');
    let corto = nome.split(['-', '_', '.']).next().unwrap_or(nome).trim_end_matches(|c: char| c.is_ascii_digit());
    if corto.chars().count() >= 2 { corto } else { nome }
}

/// Il nome detto dall'utente: «Rispondi a Marco che…», «Rispondi al commento di Anna». La trascrizione
/// scrive i nomi con la maiuscola, «a quello che chiede il prezzo» no.
pub fn nome_chiesto(detto: &str) -> Option<&str> {
    // «Metti mi piace ad Anna e rispondi a Marco»: si parte da «rispondi», se c'è.
    let risponde = |p: &str| ["rispondi", "risposta", "repli"].iter().any(|v| p.to_lowercase().starts_with(v));
    let parole = || detto.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|p| !p.is_empty());
    let c_e = parole().any(risponde);
    let mut parole = parole().skip_while(|p| if c_e { !risponde(p) } else { !["rispo", "comme", "repli"].iter().any(|v| p.to_lowercase().starts_with(v)) }).peekable();
    while let Some(p) = parole.next() {
        if ["a", "ad", "per", "di", "da"].contains(&p) && let Some(n) = parole.peek() && n.chars().next().is_some_and(char::is_uppercase) {
            return Some(n);
        }
        if ["che", "dicendo", "con"].contains(&p) {
            break;
        }
    }
    None
}

/// Il commento scelto è della persona nominata. Vero anche quando nessuno è stato nominato.
pub fn e_di_chi_ha_detto(detto: &str, autore: &str) -> bool {
    nome_chiesto(detto).is_none_or(|n| {
        let (n, tutto) = (plain(n), plain(autore).replace(' ', ""));
        // «Marko» e @marcorossi88: si confronta solo l'inizio.
        let inizio: String = tutto.chars().take(n.chars().count()).collect();
        tutto.contains(&n) || likeness(&n, &inizio) >= 0.75
    })
}

/// Il nome detto è proprio quello, a parte come si scrive: «Marko» è @marcorossi88, «Paolo» non è @paola-v
/// e «Anna» non è @giovanna. Vero anche quando nessuno è stato nominato.
pub fn nome_preciso(detto: &str, autore: &str) -> bool {
    let suono = |t: &str| {
        let mut lettere: Vec<char> = plain(t).replace("ph", "f").replace("ck", "c").chars().map(|c| match c { 'k' => 'c', 'y' | 'j' => 'i', c => c }).collect();
        lettere.dedup();
        lettere.into_iter().collect::<String>()
    };
    nome_chiesto(detto).is_none_or(|n| {
        let n = suono(n);
        autore.split(|c: char| !c.is_alphanumeric()).any(|pezzo| suono(pezzo).starts_with(&n))
    })
}

pub const SCRITTA: &str = "Fatto. È scritta e non l'ho mandata.";

/// Un sì detto chiaro. Sopra la nostra domanda vale solo questo: «Invia» e «vai» potrebbero essere
/// la domanda che torna nel microfono.
pub fn si_deciso(detto: &str) -> bool {
    let testo = plain(detto);
    testo.starts_with("va bene") || matches!(testo.split(' ').next(), Some("si" | "ok" | "okay" | "certo" | "confermo" | "procedi" | "daccordo"))
}

pub fn apro_il_video(numero: usize) -> String {
    format!("Apro il {} video.", NUMERI[numero.clamp(1, NUMERI.len()) - 1])
}

/// La domanda ha bisogno di vedere lo schermo. Così parte con la schermata già in mano.
pub fn parla_dello_schermo(detto: &str) -> bool {
    let testo = format!(" {} ", plain(detto));
    [" cursore ", " mouse ", " selezionato ", " evidenziato ", " codice ", " errore ", " guarda ", " guardi ", " scheda ", " sito ", " aiutami ", " schermo ", " schermata ", " finestra ", " pagina ", " qui ", " questo ", " questa ", " questi ", " queste ", " vedi ", " leggi ", " leggimi ", " davanti ", " bottone ",
        " pulsante ", " tasto ", " dove si ", " dove clicco ", " dove devo ", " dove trovo ", " mostrami ", " fammi vedere ", " indicami ", " evidenzia ", " sto guardando ", " video ", " articolo ", " risultato ", " link ", " primo ", " secondo ", " terzo ", " quarto ", " ultimo ", " commento ", " commenti ", " rispondi ", " rispondigli ", " risposta "]
        .iter().any(|p| testo.contains(p))
}

/// «Vedi dov'è il mio cursore?», «Che cos'è questo che ti sto indicando?»
pub fn parla_del_cursore(detto: &str) -> bool {
    let testo = format!(" {} ", plain(detto));
    [" cursore ", " mouse ", " indicando ", " indico ", " puntando ", " evidenziato ", " selezionato ", " qui ", " questo ", " questa ", " questi ", " queste ", " quello che vedi "].iter().any(|p| testo.contains(p))
}

/// Che cosa vuole sapere o vedere della cartella Download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scaricati {
    pub apri: bool,
    pub stato: bool,
}

/// «Vai sul Finder, sui download, vedi a che punto sta», «La sezione download del mio Finder».
pub fn dei_download(detto: &str) -> Option<Scaricati> {
    let testo = diretta(&plain(detto));
    let parole: Vec<&str> = testo.split(' ').collect();
    let ha = |p: &[&str]| parole.iter().any(|q| p.contains(q));
    // Un secondo verbo vuol dire che nella cartella c'è da fare qualcosa: lo fa il modello.
    let lavoro = ha(&["clicca", "cliccare", "premi", "sposta", "spostalo", "spostali", "svuota", "svuotare", "cancella", "elimina", "metti", "mettilo", "copia", "copialo", "cerca", "trova", "manda", "rinomina", "seleziona", "ordina",
        "partire", "parti", "avvia", "inizia", "leggi", "leggimi", "ultimo", "lultimo", "ultima", "lultima", "ultimi", "primo", "ferma", "annulla", "installa", "github"]);
    let altro = lavoro || ha(&["chrome", "browser", "youtube", "sito", "pagina", "mail"]) || ["fai il download", "fare il download", "fai un download"].iter().any(|v| testo.contains(v));
    if !ha(&["download", "downloads", "scaricati"]) || altro || parole.len() > 16 || ["scarica", "scaricami", "download"].contains(&parole[0]) {
        return None;
    }
    // «Apri i download e aprimi la fattura»: c'è un secondo ordine.
    let dopo = parole.iter().rposition(|p| ["download", "downloads", "scaricati"].contains(p)).map_or(&[][..], |i| &parole[i + 1..]);
    if dopo.iter().any(|p| ["apri", "aprimi", "aprilo", "aprila", "aprire", "mandalo", "mandala", "mandami", "mandamelo", "invialo", "inviala", "invia", "leggilo", "leggila", "stampa", "stampalo", "dammi", "prendi", "scegli", "clicchi", "chiudi", "caricalo", "carica", "allegalo", "allega", "scrivi", "passa"].contains(p)) {
        return None;
    }
    let posto = ha(&["finder", "esplora", "cartella"]);
    // Una parola che non parla di aprire la cartella vuol dire che c'è da fare altro: «fai pulizia nei download».
    let stato_detto = ["a che punto", "quanto manca", "ha finito", "hanno finito", "e finito", "come va", "come sta", "sta andando", "e arrivato"].iter().any(|v| testo.contains(v));
    if !stato_detto && !parole.iter().all(|p| ["vai", "apri", "guarda", "fai", "portami", "torna", "controlla", "andiamo", "mostra", "vedere", "sul", "sulla", "sui", "nei", "nel", "nella", "in", "su", "i", "il", "la", "le", "lo", "ai", "alla", "al", "a", "di", "del", "della", "dei", "mio", "miei", "mac", "pc", "computer", "e", "finder", "esplora", "sezione", "cartella", "file", "poi",
        "download", "downloads", "scaricati", "per", "favore", "ora", "adesso", "grazie", "un", "attimo", "po", "pure", "che", "ho"].contains(p)) {
        return None;
    }
    // «Vai alla sezione download di Blender» parla di un sito.
    let di_chi = parole.windows(2).any(|p| ["download", "downloads"].contains(&p[0]) && ["di", "del", "della", "dell", "su"].contains(&p[1])) && !posto;
    let stato = ["a che punto", "quanto manca", "ha finito", "hanno finito", "e finito", "come va", "come sta", "sta andando", "e arrivato"].iter().any(|v| testo.contains(v));
    let apri = posto || !di_chi && ["apri", "vai", "guarda", "portami", "torna", "fai", "controlla", "andiamo"].contains(&parole[0]);
    (apri || stato).then_some(Scaricati { apri, stato })
}

const CHAT_WHATSAPP: &str = "Open WhatsApp and open the chat named";

pub fn e_una_chat(azione: &Azione) -> bool {
    matches!(azione, Azione::Ordine(o) if o.starts_with(CHAT_WHATSAPP))
}

/// Quello che c'è davanti ha le sue chat: Instagram, Telegram, LinkedIn.
pub fn altra_chat(app: &str, indirizzo: &str) -> Option<&'static str> {
    const APP: &[(&str, &str)] = &[("telegram", "Telegram"), ("slack", "Slack"), ("discord", "Discord"), ("teams", "Teams"), ("messaggi", "Messaggi"), ("messages", "Messaggi"), ("messenger", "Messenger"), ("signal", "Signal")];
    const SITI: &[(&str, &str)] = &[("instagram.com", "Instagram"), ("messenger.com", "Messenger"), ("facebook.com", "Facebook"), ("linkedin.com", "LinkedIn"), ("web.telegram.org", "Telegram"), ("discord.com", "Discord"), ("slack.com", "Slack"),
        ("teams.microsoft.com", "Teams"), ("teams.live.com", "Teams"), ("x.com", "X"), ("tiktok.com", "TikTok"), ("skool.com", "Skool"), ("claude.ai", "Claude"), ("chatgpt.com", "ChatGPT")];
    let nome = plain(app);
    if let Some((_, dove)) = APP.iter().find(|(n, _)| nome.split(' ').any(|p| p == *n)) {
        return Some(dove);
    }
    let sito = indirizzo.split("://").nth(1)?.split(['/', '?', '#']).next()?.trim_start_matches("www.").to_lowercase();
    SITI.iter().find(|(s, _)| sito == *s || sito.ends_with(&format!(".{s}"))).map(|(_, dove)| *dove)
}

/// Un ordine che apre la strada e basta: dopo «press keys escape» o «open Paintbrush» la cosa chiesta
/// deve ancora arrivare. Accetta anche l'esito in coda, «press keys escape: riuscito».
pub fn prepara_soltanto(ordine: &str) -> bool {
    let ordine = ordine.to_lowercase();
    let ordine = ordine.rsplit_once(": ").map_or(ordine.as_str(), |(o, _)| o).trim();
    let bottone = ordine.strip_prefix("click ").map(|b| b.trim_matches(['"', '“', '”']));
    ["press keys escape", "press keys esc", "press keys cmd+n", "press keys enter"].contains(&ordine)
        || ordine.starts_with("wait ")
        || (ordine.starts_with("open ") && !ordine.starts_with("open file") && !ordine.starts_with("open folder") && ordine.split_whitespace().count() <= 4)
        || bottone.is_some_and(|b| ["cancel", "annulla", "chiudi", "close", "new document", "nuovo documento", "ok", "crea", "create"].contains(&b))
}

/// L'avviso dei cookie dei giornali: chi rifiuta paga. Non è mai quello che l'utente ha chiesto.
pub fn rifiuta_e_abbonati(ordine: &str) -> bool {
    // Conta solo quello che c'è scritto sul pulsante, non quello che gli sta vicino.
    let pulsante = ordine.split(['"', '“', '”']).nth(1).unwrap_or(ordine);
    let clic = plain(ordine).starts_with("click ");
    let ordine = format!(" {} ", plain(pulsante));
    clic && [" e ", " and ", " o ", " or "].iter().any(|e| {
        ordine.split_once(e).is_some_and(|(no, poi)| ["rifiut", "reject", "refuse", "declin"].iter().any(|r| no.contains(r)) && (parla_di_abbonarsi(poi) || ["paga ", "pay "].iter().any(|p| poi.starts_with(p))))
    })
}

pub fn parla_di_abbonarsi(detto: &str) -> bool {
    let detto = plain(detto);
    let parole: Vec<&str> = detto.split(' ').collect();
    // «Senza abbonarti» e «non voglio abbonarmi» dicono il contrario.
    parole.iter().enumerate().any(|(i, p)| {
        ["abbon", "subscri"].iter().any(|a| p.starts_with(a)) && !parole[i.saturating_sub(3)..i].iter().any(|n| ["senza", "non", "without", "not", "no", "dont"].contains(n))
    })
}

/// Chiede di mettere mano al foglio o alla scena: «disegna una casa», «mi aggiungi una sfera». Le domande
/// su quello che si vede no.
pub fn vuole_un_segno(testo: &str) -> bool {
    const VERBI: &[&str] = &["disegna", "disegnami", "disegnaci", "disegnalo", "disegnala", "disegni", "disegnare", "disegnarmi", "ridisegna", "ridisegnalo", "ridisegnala", "aggiungi", "aggiungimi", "aggiungici", "aggiungere", "sposta", "spostalo", "spostala", "sposti", "spostare", "colora", "coloralo", "colorala", "colorare", "ruota", "ruotalo", "ruotala", "ruoti", "ruotare", "dipingi", "dipingere", "modella", "modellami", "costruisci", "costruiscimi", "costruiscila", "costruire", "crea", "creami", "rifai", "rifalla", "rifallo", "rifammela", "rifammelo", "rifarla", "rifarlo"];
    let basso = testo.to_lowercase();
    let mut parole = basso.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty());
    let domanda = ["che ", "cosa", "come", "quant", "chi ", "perch", "dove", "qual", "quando", "in che", "a che", "con che", "posso", "si pu"].iter().any(|d| basso.trim_start().starts_with(d))
        || ["dove ", " come si ", " clicco", " devo ", "spiegami", "insegnami", "fammi vedere come"].iter().any(|d| basso.contains(d))
        || ["è ", "e' ", "hai ", "sei ", "c'è ", "ci sono ", "non ", "si può "].iter().any(|d| basso.trim_start().starts_with(d));
    // «Aggiungi un evento», «rifai la battuta»: con Blender davanti non parlano della scena.
    const ALTROVE: &[&str] = &["battuta", "barzelletta", "storia", "ricerca", "ricerche", "domanda", "risposta", "appunto", "appunti", "post", "mail", "email", "messaggio", "evento", "appuntamento", "promemoria", "calendario", "cartella", "file", "ricordi", "memoria", "volume", "lista", "playlist", "preferiti", "carrello", "voce", "musica", "video", "pausa", "microfono", "schermo", "vedere", "ridere", "sentire", "slogan", "testo", "frase", "frasi", "idea", "idee", "titolo", "titoli", "elenco", "riassunto", "report", "tabella", "piano", "script", "poesia", "canzone", "ricetta", "esempio", "esempi"];
    // «Fai il tetto blu», «togli l'albero», «rendila più alta»: il verbo da solo non basta, conta di che cosa si parla.
    const DEBOLI: &[&str] = &["fai", "fallo", "falla", "falle", "falli", "fammi", "fammelo", "fammela", "metti", "mettici", "mettilo", "mettila", "cambia", "cambialo", "cambiala", "rendi", "rendilo", "rendila", "togli", "toglilo", "togline", "leva", "elimina", "cancella", "gira", "giralo", "girala", "allarga", "allunga", "accorcia", "ingrandisci", "ingrandiscilo", "ingrandiscila", "rimpicciolisci", "alza", "abbassa", "duplica"];
    const DI_SCENA: &[&str] = &["blu", "azzurr", "ross", "verd", "giall", "bianc", "ner", "arancion", "viola", "rosa", "grigi", "marron", "dorat", "oro", "argent", "color", "albero", "alberi", "tett", "mur", "porta", "porte", "sole", "luna", "stell", "nuvol", "casa", "casetta", "castell", "torr", "camino", "staccionat", "fior", "prat", "cub", "sfer", "cilindr", "con", "piramid", "bandier", "pont", "gradin", "scal", "ruot", "rett", "cerchi", "line"];
    const MISURE: &[&str] = &["grand", "piccol", "alt", "bass", "larg", "strett", "lung", "cort", "scur", "chiar", "spess", "sottil"];
    let tutte: Vec<&str> = basso.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect();
    // La radice con la sua desinenza: «rosso» e «rosse» sì, «nervoso» e «conto» no.
    let radice = |p: &str, r: &str| p.strip_prefix(r).is_some_and(|coda| coda.len() <= 2 && coda.chars().all(|c| "aeiouh".contains(c)));
    let misura = tutte.windows(2).any(|d| ["più", "piu", "meno"].contains(&d[0]) && MISURE.iter().any(|m| radice(d[1], m)));
    let debole = tutte.iter().any(|p| DEBOLI.contains(p)) && (misura || tutte.iter().any(|p| DI_SCENA.iter().any(|r| *p != "con" && *p != "come" && *p != "neo" && radice(p, r))));
    !domanda && !tutte.iter().any(|p| ALTROVE.contains(p)) && (debole || parole.any(|p| VERBI.contains(&p)))
}

/// Dopo la prima cosa ne vuole un'altra: «costruisci una casa e poi apri YouTube».
pub fn a_piu_passi(testo: &str) -> bool {
    let testo = format!(" {} ", plain(testo));
    [" poi ", " dopo ", " infine ", " e apri", " e cerca", " e scrivi", " e dimmi ", " e leggi", " e manda", " e vai ", " e salva"].iter().any(|p| testo.contains(p))
}

/// Dà per fatta una cosa, o dice che la sta facendo: senza un ordine partito non è vero. «Sono tre»,
/// «dove lo metto?» e una risposta a voce no.
pub fn si_vanta(frase: &str) -> bool {
    const PAROLE: &[&str] = &["ecco", "eccolo", "eccola", "eccoli", "eccole", "fatto", "fatta", "fatti", "fatte", "pronto", "pronta", "aggiungo", "disegno", "ridisegno", "costruisco", "ricostruisco", "modello", "creo", "faccio", "rifaccio", "metto", "cambio", "coloro", "sposto", "ruoto", "giro", "tolgo", "levo", "elimino", "cancello", "alzo", "abbasso", "allargo", "allungo", "accorcio", "ingrandisco", "rimpicciolisco", "duplico", "dipingo", "rendo", "lavoro", "penso"];
    const RADICI: &[&str] = &["aggiunt", "disegnat", "ridisegnat", "costruit", "creat", "mess", "cambiat", "colorat", "spostat", "ruotat", "girat", "tolt", "levat", "eliminat", "cancellat", "alzat", "abbassat", "allargat", "allungat", "accorciat", "ingrandit", "rimpicciolit", "duplicat", "dipint", "modellat", "rifatt"];
    let basso = frase.to_lowercase();
    // «Dove lo metto?» chiede e basta. «Ecco l'albero, ti piace?» no.
    let dette = basso.split_inclusive(['.', '!', '?']).filter(|f| !f.ends_with('?') || f.trim_start().starts_with("ecco"));
    dette.flat_map(|f| f.split(|c: char| !c.is_alphanumeric())).any(|p| PAROLE.contains(&p) || RADICI.iter().any(|r| p.strip_prefix(r).is_some_and(|c| ["o", "a", "i", "e"].contains(&c))))
}

/// Chiede un disegno o un modello e dice in quale programma: «costruisci una casa in Blender».
pub fn nomina_il_disegno(testo: &str) -> bool {
    let basso = testo.to_lowercase();
    ["blender", "paint"].iter().any(|p| basso.contains(p))
        && basso.split(|c: char| !c.is_alphanumeric()).any(|p| ["disegn", "ridisegn", "costrui", "modell", "dipin"].iter().any(|v| p.starts_with(v)))
}

/// Quel passo, con il suo esito in coda, ha cambiato il foglio o la scena. Scegliere uno strumento,
/// preparare il foglio o un tentativo fallito no.
pub fn lascia_un_segno(fatto: &str, blender: bool) -> bool {
    let fatto = fatto.to_lowercase();
    let riuscito = fatto.ends_with(": riuscito") || fatto.ends_with(": fatto, da controllare sullo schermo") || fatto.contains(": partito, ma");
    if !riuscito || prepara_soltanto(&fatto) || si_scorre(&fatto) {
        return false;
    }
    if let Some(tasti) = fatto.strip_prefix("press keys ") {
        // Annulla, elimina, duplica, incolla: «togli il cerchio» si fa anche così.
        let cambiano = ["cmd+z", "ctrl+z", "cmd+shift+z", "ctrl+y", "delete", "backspace", "cmd+d", "ctrl+d", "cmd+x", "ctrl+x", "cmd+v", "ctrl+v"];
        return blender || tasti.split([':', ',', ' ']).any(|t| cambiano.contains(&t));
    }
    if fatto.starts_with("click at ") {
        return !blender;
    }
    const STRUMENTI: &[&str] = &["pennell", "brush", "matita", "pencil", "penna", "gomma", "eraser", "strument", "tool", "selez", "select", "color", "spessor", "stroke", "line", "secchi", "bucket", "riempi", "fill"];
    !(fatto.starts_with("click ") && STRUMENTI.iter().any(|s| fatto.contains(s)))
}

fn si_scorre(fatto: &str) -> bool {
    ["scroll", "wait", "list folder", "check downloads", "go to", "show window"].iter().any(|s| fatto.starts_with(s))
}

/// La frase senza la proposta finale: «È aperto. Vuoi che lo chiuda?» diventa «È aperto.» Niente quando
/// c'era solo quella. «Vuoi quello rosso o quello blu?» è una domanda vera e resta.
pub fn senza_proposte(frase: &str) -> Option<String> {
    let (mut parti, mut da) = (Vec::new(), 0);
    let lettere: Vec<(usize, char)> = frase.char_indices().collect();
    for (i, (at, c)) in lettere.iter().enumerate() {
        if matches!(c, '.' | '?' | '!') && lettere.get(i + 1).is_none_or(|(_, d)| *d == ' ') {
            let fine = at + c.len_utf8();
            parti.push(&frase[da..fine]);
            da = fine;
        }
    }
    parti.push(&frase[da..]);
    let propone = |p: &str| {
        let t = plain(&senza_regia(p));
        ["vuoi che ", "se vuoi ", "dimmi se vuoi", "fammi sapere se", "posso farlo", "procedo", "confermi", "lo faccio", "continuo"].iter().any(|v| t.starts_with(v)) && (p.trim_end().ends_with('?') || t.starts_with("se vuoi") || t.starts_with("dimmi se") || t.starts_with("fammi sapere"))
    };
    let resto = parti.iter().filter(|p| !propone(p)).copied().collect::<String>().trim().to_owned();
    // Un verso da solo non è una risposta.
    (plain(&senza_regia(&resto)).split(' ').filter(|p| !["", "mmh", "allora", "eh", "dunque", "ecco"].contains(p)).count() > 0).then_some(resto)
}

/// Le finestre da chiudere: di quale app, o quella davanti, e se tutte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chiusura {
    pub app: Option<String>,
    pub tutte: bool,
}

/// «Chiudi la finestra del Finder», «Chiudi tutte le finestre del Terminale», «Chiudi WhatsApp».
pub fn chiudi_finestre(detto: &str) -> Option<Chiusura> {
    let testo = diretta(&plain(detto));
    let testo = ["", " per favore", " grazie", " adesso", " ora"].iter().filter_map(|c| testo.strip_suffix(c)).min_by_key(|t| t.len()).unwrap_or(&testo);
    let testo = ["mi riesci a ", "riesci a ", "mi puoi ", "mi "].iter().find_map(|c| testo.strip_prefix(c)).unwrap_or(testo);
    // «Mi chiedi WhatsApp?»: davanti al nome di un'app è «chiudi» sentito male.
    let male = ["chiedi ", "chiedere ", "chiedimi ", "chiedermi "].iter().find_map(|v| testo.strip_prefix(v)).filter(|r| app_dette(r).next().is_some());
    let resto = male.or_else(|| ["chiudi ", "chiudimi ", "chiudere ", "chiudermi "].iter().find_map(|v| testo.strip_prefix(v)))?;
    let di = |r: &str| ["del ", "della ", "dell ", "dello ", "dei ", "di ", "su ", "sul "].iter().find_map(|v| r.strip_prefix(v)).map(str::to_owned);
    let conosciuta = |nome: &str| -> Option<String> {
        let nome = ["il ", "la ", "lo ", "l ", "i ", "le ", "l app ", "l applicazione "].iter().filter_map(|a| nome.strip_prefix(a)).min_by_key(|n| n.len()).unwrap_or(nome);
        let nome = if nome == "terminali" { "terminale" } else { nome };
        let nota = app_dette(nome).next().is_some() || (nome.split(' ').count() <= 3 && crate::sistema::installata(nome).is_some());
        nota.then(|| nome.to_owned())
    };
    if ["la finestra", "questa finestra", "finestra", "la finestra davanti", "quella finestra"].contains(&resto) {
        return Some(Chiusura { app: None, tutte: false });
    }
    for (capo, tutte) in [("tutte le finestre ", true), ("le finestre ", true), ("la finestra ", false), ("finestra ", false)] {
        if let Some(app) = resto.strip_prefix(capo).and_then(di) {
            return Some(Chiusura { app: Some(conosciuta(&app)?), tutte });
        }
    }
    conosciuta(resto).map(|app| Chiusura { app: Some(app), tutte: true })
}

/// La finestra di quell'app, comunque la si chiami: «terminale» e «Terminal», «chrome» e «Google Chrome».
pub fn stessa_app(finestra: &str, nome: &str) -> bool {
    let (finestra, nome) = (plain(finestra), plain(nome));
    let nomi = app_dette(&nome).flat_map(|(_, v, d)| [plain(v), plain(d).trim_start_matches("il ").trim_start_matches("la ").to_owned()]).chain([nome.clone()]);
    !nome.is_empty() && nomi.into_iter().any(|n| n == finestra || finestra.split(' ').next_back() == Some(n.as_str()))
}

/// «Chiuditi, Ultron»: la barra sparisce.
pub fn si_chiude(detto: &str) -> bool {
    let testo = plain(detto);
    let testo = testo.split(' ').filter(|p| !["ultron", "altron", "ok", "ora", "adesso", "pure", "grazie", "puoi"].contains(p)).collect::<Vec<_>>().join(" ");
    ["chiuditi", "chiuderti", "nasconditi", "nasconderti", "sparisci", "sparire", "spegniti", "spegnerti", "vai via", "vattene", "vai a dormire", "andare"].contains(&testo.as_str())
        || ["chiudi ultron", "chiudi questa barra", "chiudi la barra"].contains(&plain(detto).as_str())
}

/// Chiede della storia stessa: tenerla vorrebbe dire ritrovarci dentro la domanda. «Scrivi a Marco che ieri
/// ero malato» invece è una richiesta come le altre.
pub fn chiede_della_storia(detto: &str) -> bool {
    let testo = format!(" {} ", parole(detto));
    parla_del_passato(detto) && [" ti ricordi ", " te lo ricordi ", " te la ricordi ", " ricordi quando ", " ricordi che ", " ricordi cosa ", " vi ricordate ", " abbiamo fatto ", " avevamo fatto ", " hai fatto ", " avevi fatto ", " ti ho chiesto ", " ti avevo chiesto ", " avevo chiesto ", " nella storia "].iter().any(|v| testo.contains(v))
        && !["rifa", "rifammi", "rifai", "rifallo", "rifalla", "ripeti", "riapri"].iter().any(|v| testo.contains(&format!(" {v} ")))
}

/// Nella frase c'è scritto che la ricerca va fatta su internet.
pub fn sul_web(detto: &str) -> bool {
    plain(detto).split(' ').any(|p| ["google", "internet", "web", "online", "rete", "googla"].contains(&p))
}

/// «Abbassa la voce», «parla più forte»: riguarda la nostra voce, non il volume del Mac.
pub fn tono_di_voce(detto: &str) -> Option<i32> {
    let testo = format!(" {} ", plain(detto));
    let ha = |p: &[&str]| p.iter().any(|v| testo.contains(v));
    if testo.split(' ').count() > 12 {
        return None;
    }
    // «Riduci il tono formale della mail», «alza la voce del video»: non parlano di noi.
    let nostra = [" la voce ", " la tua voce ", " il tono di voce ", " il tono della voce ", " il tono "].iter().any(|v| testo.split_once(v).is_some_and(|(_, dopo)| {
        dopo.is_empty() || ["per ", "un ", "grazie", "ora", "adesso", "che ", "ultron", "ancora", "cosi", "troppo"].iter().any(|d| dopo.starts_with(d))
    }));
    // «Perché in questo video parla piano?» è una domanda su un altro.
    if ["perche ", "come ", "chi ", "quando ", "che ", "cosa "].iter().any(|d| testo.trim_start().starts_with(d)) || ha(&[" video ", " film ", " canzone "]) {
        return None;
    }
    if ha(&[" parla piu piano ", " parla piano ", " parlare piu piano ", " parla a bassa voce ", " a voce piu bassa "]) || nostra && ha(&[" abbass", " riduci ", " diminuisci "]) {
        Some(-30)
    } else if ha(&[" parla piu forte ", " parlare piu forte ", " non ti sento "]) || nostra && ha(&[" alza", " aumenta "]) {
        Some(30)
    } else {
        None
    }
}

/// La voce che l'utente vuole sentire.
#[derive(Debug, Clone, PartialEq)]
pub enum QualeVoce {
    /// Quella fatta da una sua registrazione.
    Mia,
    /// Quella di Ultron.
    Tua,
    /// Quella con cui Ultron è nato.
    Partenza,
    /// Quella che c'era prima di questa.
    Prima,
    Nome(String),
    /// Una qualsiasi tranne questa.
    Senza(String),
}

/// «Usa la mia voce», «torna alla voce di Enzo e dimmi che ore sono»: la voce chiesta e il resto della
/// richiesta. Una parola che non c'entra, come in «cambia la voce del video», vuol dire che si parla d'altro.
pub fn cambia_voce(detto: &str, nomi: &[String]) -> Option<(QualeVoce, Option<String>)> {
    const INIZIO: &[&str] = &["ultron", "altron", "ok", "okay", "senti", "ehi", "hey", "allora", "ora", "adesso", "dai", "bene", "perfetto", "per", "favore", "mi", "ti", "puoi", "potresti", "riesci", "a", "e", "no", "si", "poi", "voglio", "vorrei", "che", "tu", "prova", "vai", "fammi"];
    const CAMBIA: &[&str] = &["cambia", "cambiare", "cambi", "cambiati", "switcha", "switch", "switchare", "suiccia"];
    const PARLA: &[&str] = &["parla", "parlare", "parlami", "parlarmi", "parli"];
    const TORNA: &[&str] = &["torna", "tornare", "torni", "ritorna", "ritornare", "rimetti", "rimettere"];
    const USA: &[&str] = &["usa", "usi", "usare", "metti", "mettere", "mettiti", "mettici", "passa", "passare", "passi", "rispondi", "rispondere", "rispondimi", "rispondermi", "attiva", "attivare", "ripristina", "ripristinare", "riprendi", "sentire"];
    const NEGA: &[&str] = &["non", "smetti", "smettila", "basta", "togli", "leva"];
    const LEGA: &[&str] = &["voce", "voci", "ora", "adesso", "subito", "a", "ad", "al", "alla", "con", "la", "l", "in", "di", "del", "della", "da", "un", "una", "nuovo", "ancora", "indietro", "pure", "usando", "quella", "come", "tu", "piu", "che", "avevamo", "avevi", "usavi", "usavamo", "c", "era",
        "per", "favore", "piacere", "grazie", "ultron", "dai", "attimo", "po", "e", "ed", "poi"];
    const DI_PARTENZA: &[&str] = &["default", "normale", "originale", "standard", "predefinita", "partenza", "fabbrica", "base"];
    const DI_SEMPRE: &[&str] = &["tua", "solita", "sempre"];
    const DI_PRIMA: &[&str] = &["prima", "precedente", "vecchia", "altra"];
    const POI: &[&str] = &["e", "ed", "poi"];
    const A_QUALCUNO: &[&str] = &["rispondi", "rispondere", "rispondimi", "rispondermi"];
    let verbo = |p: &str| [CAMBIA, PARLA, TORNA, USA].iter().any(|v| v.contains(&p));
    // Le parole con il punto in cui cominciano, per ritrovare il resto della frase com'è stato detto.
    let mut parole: Vec<(usize, String)> = Vec::new();
    let mut aperta = None;
    for (i, c) in detto.char_indices().chain([(detto.len(), ' ')]) {
        match (aperta, c.is_alphanumeric()) {
            (None, true) => aperta = Some(i),
            (Some(da), false) => { parole.push((da, plain(&detto[da..i]))); aperta = None; }
            _ => {}
        }
    }
    let parola = |i: usize| parole.get(i).map_or("", |(_, p)| p.as_str());
    // Il nome di una voce che comincia qui, e quante parole è lungo.
    let nome_a = |i: usize| nomi.iter().filter_map(|n| {
        let suo = plain(n);
        let lungo = suo.split(' ').count();
        let sentito = parole.get(i..i + lungo)?.iter().map(|(_, p)| p.as_str()).collect::<Vec<_>>().join(" ");
        let simile = likeness(&suo, &sentito);
        // Un nome sentito male vale solo dove ci si aspetta un nome.
        let atteso = i > 0 && ["di", "voce"].contains(&parola(i - 1));
        (simile == 1.0 || simile >= 0.75 && atteso && !LEGA.contains(&parola(i))).then_some((simile, lungo, n))
    }).max_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap_or(std::cmp::Ordering::Equal)).map(|(_, lungo, n)| (lungo, n));
    let di_voce = |p: &str| p == "mia" || [DI_PARTENZA, DI_SEMPRE, DI_PRIMA].iter().any(|v| v.contains(&p));
    // Un'altra frase comincia dopo una «e» o un segno.
    let stacca = |i: usize| i > 0 && (POI.contains(&parola(i)) || POI.contains(&parola(i - 1)) || detto[parole[i - 1].0..parole[i].0].contains([',', '.', ';', ':', '!', '?']));
    // «E rispondi a Marco» è un'altra richiesta, «e usa la mia» e «per favore» no: di queste due solo la prima
    // dice una voce. Un nome da solo basta finché una voce non è stata detta: «cambia voce, metti Marco».
    let ancora_la_voce = |da: usize, gia: bool| {
        let (mut i, mut segno, mut ordine, mut nome, mut persona) = (da, false, false, false, false);
        while i < parole.len() && (i == da || !stacca(i)) {
            let p = parola(i);
            if let Some((lungo, _)) = nome_a(i) {
                (ordine, nome) = (true, true);
                i += lungo;
                continue;
            }
            if !(LEGA.contains(&p) || verbo(p) || di_voce(p)) {
                return None;
            }
            persona |= A_QUALCUNO.contains(&p) || PARLA.contains(&p);
            segno |= ["voce", "voci", "quella"].contains(&p) || di_voce(p) && !DI_PRIMA.contains(&p);
            ordine |= verbo(p);
            i += 1;
        }
        let voce = segno || nome && !gia && !persona;
        (voce || !ordine).then_some(voce)
    };
    let mut i = (0..parole.len()).find(|i| !INIZIO.contains(&parola(*i)))?;
    let mut nega = NEGA.contains(&parola(i));
    if nega {
        i += 1;
    } else if !verbo(parola(i)) {
        return None;
    }
    let (inizio, mut primo) = (i, parola(i));
    let (mut quale, mut resto): (Option<QualeVoce>, Option<String>) = (None, None);
    while i < parole.len() {
        let p = parola(i);
        if stacca(i) && (quale.is_some() || CAMBIA.contains(&primo) && (0..i).any(|j| parola(j) == "voce")) {
            let Some(dopo) = (i..parole.len()).find(|j| !POI.contains(&parola(*j))) else { break };
            match ancora_la_voce(dopo, quale.is_some()) {
                None => {
                    resto = Some(detto[parole[dopo].0..].trim().to_owned());
                    break;
                }
                // «Non usare la mia voce, usa quella di Enzo»: conta quella che si vuole.
                Some(true) if nega && quale.is_some() => (nega, quale, primo) = (false, None, parola(dopo)),
                Some(_) => {}
            }
            i = dopo;
        }
        let p = if POI.contains(&p) { parola(i) } else { p };
        let nome = nome_a(i);
        let trovata = match p {
            // «Torna da Marco» è una persona, «cambia voce da Enzo a Marco» no.
            _ if nome.is_some() && i > 0 && parola(i - 1) == "da" && !CAMBIA.contains(&primo) => return None,
            // «Rispondi a Marco con la mia voce» è una risposta a Marco.
            _ if nome.is_some() && i > 0 && A_QUALCUNO.contains(&primo) && !["di", "voce", "come", "quella"].contains(&parola(i - 1)) => return None,
            _ if nome.is_some() => nome.map(|(_, n)| QualeVoce::Nome(n.clone())),
            "mia" => Some(QualeVoce::Mia),
            "me" if parole.iter().any(|(_, p)| PARLA.contains(&p.as_str())) && parole.iter().any(|(_, p)| p == "come") => Some(QualeVoce::Mia),
            _ if DI_PARTENZA.contains(&p) => Some(QualeVoce::Partenza),
            _ if DI_SEMPRE.contains(&p) => Some(QualeVoce::Tua),
            // «La prima voce» e «passa alla voce precedente» possono essere quelle di un menu.
            "prima" if ["voce", "voci"].contains(&parola(i + 1)) => return None,
            "precedente" if !CAMBIA.contains(&primo) && !TORNA.contains(&primo) => return None,
            _ if DI_PRIMA.contains(&p) => Some(QualeVoce::Prima),
            _ => None,
        };
        match trovata {
            // «La tua voce di prima» è sempre la sua.
            Some(QualeVoce::Prima) if quale.is_some() => {}
            Some(che) => quale = Some(che),
            None if LEGA.contains(&p) || verbo(p) => {}
            None => return None,
        }
        i += nome.map_or(1, |(lungo, _)| lungo);
    }
    let dette = &parole[..i.min(parole.len())];
    let detta = dette.iter().any(|(_, p)| ["voce", "voci"].contains(&p.as_str()));
    let intesa = dette.iter().any(|(_, p)| PARLA.contains(&p.as_str())) && dette.iter().any(|(_, p)| p == "come")
        || matches!(quale, Some(QualeVoce::Nome(_))) && (TORNA.contains(&primo) || CAMBIA.contains(&primo));
    if !detta && !intesa {
        return None;
    }
    // «Cambia la tua voce» ne vuole un'altra, «cambia e metti la tua» no.
    let la_cambia = CAMBIA.contains(&primo) && !dette.iter().skip(inizio + 1).any(|(_, p)| verbo(p)) && dette.windows(2).any(|d| d[0].1 == "la" && d[1].1 == "tua");
    match quale {
        Some(QualeVoce::Mia) if nega => Some((QualeVoce::Tua, resto)),
        Some(QualeVoce::Nome(n)) if nega => Some((QualeVoce::Senza(n), resto)),
        _ if nega => None,
        None if CAMBIA.contains(&primo) => Some((QualeVoce::Prima, resto)),
        Some(QualeVoce::Tua) if la_cambia => Some((QualeVoce::Prima, resto)),
        quale => quale.map(|q| (q, resto)),
    }
}

/// «Vai sui commenti e leggimi i primi tre»: quanti commenti servono.
pub fn leggi_commenti(detto: &str) -> Option<usize> {
    let testo = plain(detto);
    let parole: Vec<&str> = testo.split(' ').collect();
    let chiede = parole.iter().any(|p| ["leggi", "leggimi", "leggermi", "leggerli", "leggili", "leggere", "dimmi", "dirmi", "dicono", "dice", "riassumi", "riassumimi", "scrivono", "pensano"].contains(p));
    let scrive = parole.iter().any(|p| ["scrivi", "scrivere", "scrivimi", "lascia", "lasciare", "aggiungi", "pubblica", "posta", "metti"].contains(p));
    if scrive || !parole.iter().any(|p| ["commenti", "commento"].contains(p)) || !chiede || risposta_a_un_commento(detto).is_some() {
        return None;
    }
    const QUANTI: [&str; 10] = ["un", "due", "tre", "quattro", "cinque", "sei", "sette", "otto", "nove", "dieci"];
    let numero = parole.iter().find_map(|p| p.parse::<usize>().ok().or_else(|| QUANTI.iter().skip(1).position(|q| q == p).map(|i| i + 2)));
    let quale = parole.iter().find_map(|p| NUMERI.iter().position(|n| n == p)).map(|i| i + 1);
    Some(numero.or(quale).unwrap_or(5).clamp(1, 12))
}

/// La domanda riguarda il calendario e non le mail.
pub fn di_calendario(detto: &str) -> bool {
    let testo = plain(detto);
    let ha = |p: &[&str]| testo.split(' ').any(|q| p.contains(&q));
    ha(&["calendario", "agenda", "impegni", "impegno", "appuntamenti", "appuntamento", "riunioni", "riunione", "call", "meeting", "eventi"]) && !ha(&["mail", "email", "posta", "scritto", "scrive", "scrivono"])
}

/// «L'appuntamento» arriva attaccato, «lappuntamento».
fn senza_articolo(parola: &str) -> &str {
    ["nell", "dell", "sull", "all", "un", "l"].iter().find_map(|a| parola.strip_prefix(a).filter(|p| ["appuntamento", "impegno", "agenda", "email"].contains(p))).unwrap_or(parola)
}

/// «Che impegni ho domani?», «Leggimi le ultime mail»: una domanda sulla propria posta o sul proprio
/// calendario, da fare subito alla sessione che li legge. Conta come comincia: solo le forme sicure. Il
/// resto passa al modello, che la posta la può chiedere lo stesso.
pub fn posta(detto: &str) -> bool {
    let intero = plain(detto);
    let mut testo = intero.as_str();
    // Le parole con cui si comincia a parlare.
    while let Some(resto) = ["ultron ", "ehi ", "ehm ", "ok ", "senti ", "scusa ", "allora ", "dunque ", "ecco ", "ora ", "adesso ", "mi dici ", "mi sai dire ", "sai dirmi ", "puoi dirmi ", "dimmi ", "fammi sapere ", "puoi ", "potresti ", "e "].iter().find_map(|v| testo.strip_prefix(v)) {
        testo = resto;
    }
    let testo = testo.replace(" e mail", " mail");
    let parole: Vec<&str> = testo.split(' ').map(senza_articolo).collect();
    const MAIL: &[&str] = &["mail", "email", "posta"];
    const AGENDA: &[&str] = &["impegni", "impegno", "appuntamenti", "appuntamento", "calendario", "agenda"];
    const INCONTRI: &[&str] = &["riunioni", "riunione", "call", "meeting"];
    let Some(dove) = parole.iter().position(|p| MAIL.contains(p) || AGENDA.contains(p) || INCONTRI.contains(p)) else { return false };
    let che = parole[dove];
    let comincia = |v: &[&str]| v.iter().any(|c| testo.starts_with(c));
    let sua = parole.iter().any(|p| ["ho", "abbiamo", "mi", "mio", "mia", "miei", "mie", "nostri", "nostre"].contains(p));
    let quando = parole.iter().any(|p| ["oggi", "domani", "dopodomani", "stasera", "stamattina", "settimana", "prossima", "prossime", "prossimo", "prossimi", "lunedi", "martedi", "mercoledi", "giovedi", "venerdi", "sabato", "domenica"].contains(p));
    let forma = if comincia(&["che ", "quali ", "quale ", "quante ", "quanti ", "quant "]) {
        // «Che impegni ho», «Quali mail non ho letto». «Quante mail si mandano al mondo» no.
        dove <= 2 && (sua || quando || parole.iter().any(|p| ["arrivate", "arrivata", "nuove", "lette"].contains(p)))
    } else if comincia(&["ho ", "abbiamo ", "ci sono ", "ce ", "c e ", "sono arrivate ", "e arrivata ", "mi e arrivata ", "mi sono arrivate "]) {
        // Con il punto è un racconto: «Ho una call ora».
        dove <= 5 && detto.trim_end().ends_with('?')
    } else if comincia(&["leggi ", "leggimi ", "riassumi ", "riassumimi ", "controlla ", "guarda ", "elencami ", "dammi "]) {
        dove <= 4 && (!INCONTRI.contains(&che) || quando && comincia(&["controlla ", "guarda ", "elencami ", "dammi "]))
    } else if comincia(&["quando ho ", "a che ora ho ", "con chi ho ", "quando e la prossima ", "quando e il prossimo "]) {
        dove <= 6 && !MAIL.contains(&che)
    } else if comincia(&["cosa ho ", "che cosa ho ", "cosa c e ", "cosa ce ", "che cosa c e ", "che cosa ce "]) {
        dove <= 5 && !INCONTRI.contains(&che)
    } else if comincia(&["chi mi ha scritto ", "chi mi scrive ", "cosa mi ha scritto ", "che cosa mi ha scritto "]) {
        MAIL.contains(&che)
    } else {
        comincia(&["cerca ", "cercami ", "trova ", "trovami "]) && (dove <= 2 || ["nella posta", "nelle mail", "tra le mail", "fra le mail", "in calendario", "nel calendario", "nella posta elettronica"].iter().any(|v| testo.contains(v)))
    };
    // Una cosa da fare, una del passato, una di altri o quello che si vede sullo schermo.
    let altro = parole.iter().any(|p| ["scrivi", "scrivere", "scrivimi", "rispondi", "rispondere", "rispondigli", "manda", "mandare", "mandami", "mandagli", "invia", "inviare", "inoltra", "inoltrare", "apri", "aprimi", "aprire", "crea", "aggiungi", "metti", "sposta", "cancella", "elimina", "archivia", "vai", "clicca", "segna",
        "segnati", "fissa", "prenota", "prepara", "traduci", "stampa", "scarica", "abbassa", "alza", "chiudi", "spegni", "spegniti", "silenzio", "schermo", "pagina", "davanti", "aperta", "aperto", "aperte", "guardando", "vedi", "vedo", "questa", "quella", "note", "nota", "ricordati", "ricorda", "ricordami", "salva", "poi", "sito",
        "vicina", "vicino", "vicine", "vicini", "consigli", "consigliami", "comprare", "comprarmi", "scrivendo", "center", "annulla", "disdici", "gmail", "outlook", "internet", "google", "elettronica", "certificata", "phishing", "ufficio", "spesa", "avevamo", "siamo", "ieri", "scorsa", "scorso", "deciso", "parlato", "andata", "fatto", "2030", "digitale", "marketing"].contains(p))
        && !(testo.contains("questa settimana") && !parole.iter().any(|p| ["apri", "aprimi", "scrivi", "rispondi", "manda", "poi"].contains(p)));
    // «Trova la mail di Marco e inoltrala a Luca»: dopo averla trovata c'è da fare.
    let con_pronome = parole.iter().any(|p| ["la", "lo", "le", "li", "gliela", "glielo", "mela", "melo"].iter().any(|f| p.strip_suffix(f).is_some_and(|v| ["apri", "inoltra", "annulla", "sposta", "archivia", "manda", "invia", "stampa", "scarica", "segna", "salva", "conferma", "gira", "condividi", "traduci", "mostra", "chiudi", "metti", "rimanda", "aggiungi", "accetta", "rifiuta", "copia"].contains(&v))));
    // Dopo «e» può esserci un'altra cosa da guardare, non un ordine: «…e disdicilo», «…e cestina le newsletter».
    let seguito = parole.iter().enumerate().skip(dove + 1).any(|(i, p)| *p == "e" && parole.get(i + 1).is_some_and(|q| !MAIL.contains(q) && !AGENDA.contains(q) && !INCONTRI.contains(q)
        && !["il", "lo", "la", "i", "gli", "le", "l", "un", "una", "di", "da", "del", "della", "dei", "in", "a", "per", "con", "oggi", "domani", "dopodomani", "stasera", "lunedi", "martedi", "mercoledi", "giovedi", "venerdi", "sabato", "domenica", "quelli", "quelle", "quali", "che", "chi", "cosa", "quando", "dimmi", "dammi", "riassumi", "riassumile", "riassumila", "leggila", "leggile", "leggimele", "leggimela"].contains(q)));
    let crudo: Vec<&str> = testo.split(' ').collect();
    let una_qualsiasi = comincia(&["cerca ", "cercami ", "trova ", "trovami ", "dammi "]) && (crudo.iter().any(|p| ["unagenda", "unemail"].contains(p)) || dove > 0 && ["un", "una"].contains(&parole[dove - 1]));
    // «Che riunione noiosa oggi» è un commento.
    let commento = che == "riunione" && comincia(&["che "]) && !sua && !parole.contains(&"sono") && !parole.contains(&"ce");
    let altro = altro || con_pronome || seguito || una_qualsiasi || commento || ["selezionata", "selezionate", "evidenziata"].iter().any(|p| parole.contains(p)) || comincia(&["dammi "]) && !parole.get(1).is_some_and(|p| ["le", "gli", "i", "la", "il", "l", "ultime", "ultimi", "tutti", "tutte"].contains(p)) || testo.contains("call to action") || ["calendario", "agenda"].contains(&che) && parole.get(dove + 1).is_some_and(|p| p.starts_with("20") && p.len() == 4);
    // «Il calendario della Serie A», «l'agenda del Corriere»: di qualcun altro.
    let altrui = ["calendario", "agenda"].contains(&che) && parole.get(dove + 1).is_some_and(|p| ["di", "del", "della", "delle", "dei", "degli"].contains(p))
        && !parole.get(dove + 2).is_some_and(|p| ["oggi", "domani", "dopodomani", "settimana", "mese", "lavoro", "lunedi", "martedi", "mercoledi", "giovedi", "venerdi", "sabato", "domenica", "google", "prossima", "prossimo", "questa", "giorno"].contains(p));
    // «Leggimi la mail» senza dire quale è quella che ha davanti.
    let vaga = comincia(&["leggi ", "leggimi ", "riassumi ", "riassumimi "]) && dove + 1 == parole.len() && ["la", "una", "sta"].contains(&parole[dove - 1]);
    // Dopo la domanda ce n'è un'altra, o un ordine: «Che mail ha mandato? Apri quella».
    let due_frasi = detto.trim_end_matches(['?', '.', '!', ' ']).split(['?', '.', '!', ';', ',']).any(|pezzo| { let p = plain(pezzo); !p.is_empty() && intero.find(&p).is_some_and(|da| intero[..da].split(' ').any(|q| MAIL.contains(&q) || AGENDA.contains(&q) || INCONTRI.contains(&q))) });
    forma && !altro && !altrui && !vaga && !due_frasi && parole.len() <= 18
}

/// «Perfetto, ricordati come si fa», «Ok bravo, salvalo come giro del mattino».
fn dopo_i_complimenti(testo: &str) -> String {
    let mut resto = diretta(testo);
    while let Some(dopo) = ["perfetto ", "bene ", "benissimo ", "ottimo ", "bravo ", "bravissimo ", "grande ", "grazie ", "esatto ", "va bene ", "ci siamo ", "si ", "molto bene ", "fantastico "].iter().find_map(|c| resto.strip_prefix(c)) {
        resto = diretta(dopo);
    }
    resto
}

const DA_TENERE: &[&str] = &["ricordati", "ricorda", "ricordatelo", "salva", "salvalo", "salvala", "salvami", "memorizza", "memorizzalo", "impara", "imparalo", "imparati"];

/// Una richiesta che parla solo di imparare. «Vai su Ansa e impara come si fa» no: prima c'è da fare.
pub fn solo_da_imparare(detto: &str) -> bool {
    dopo_i_complimenti(&plain(detto)).split(' ').next().is_some_and(|p| DA_TENERE.contains(&p) || p.starts_with("chiamal"))
}

/// «Ricordati come si fa, chiamalo notizie del mattino», «Salva le ultime tre cose come giro del mattino»:
/// il nome e quante richieste comprende. Senza un nome decide il modello.
pub fn da_imparare(detto: &str) -> Option<(String, usize)> {
    let testo = format!("{} ", dopo_i_complimenti(&plain(detto)));
    let primo = testo.split(' ').next()?;
    if !DA_TENERE.contains(&primo) {
        return None;
    }
    let nome = [" chiamalo ", " chiamala ", " chiamali ", " chiamale ", " con il nome di ", " col nome di ", " con il nome ", " col nome ", " come "].iter().find_map(|c| testo.rsplit_once(c).map(|(p, n)| (p.to_owned(), n.trim())))?;
    let (prima, nome) = nome;
    let nome = ["il ", "la ", "lo ", "le ", "i ", "di "].iter().find_map(|a| nome.strip_prefix(a)).unwrap_or(nome);
    if nome.is_empty() || nome.split(' ').count() > 6 || ["si fa", "hai fatto", "abbiamo fatto", "prima", "adesso"].iter().any(|n| nome.starts_with(n)) {
        return None;
    }
    let parole: Vec<&str> = testo.trim().split(' ').collect();
    // «Le ultime tre cose», «le ultime due» sì. «Le ultime tre foto» no.
    let ultime = parole.windows(3).any(|p| ["ultime", "ultimi", "queste", "questi"].contains(&p[0]) && ["due", "tre", "quattro", "cinque", "sei"].contains(&p[1]) && ["cose", "richieste", "azioni", "passi", "passaggi", "come", "e", "che"].contains(&p[2])
        || p[0] == "ultime" && p[1] == "cose") || parole.windows(3).any(|p| p[0] == "queste" && p[1] == "ultime" && ["due", "tre", "quattro", "cinque", "sei"].contains(&p[2]));
    // Un modo di fare le cose, detto apertamente. «Salvalo come PDF» parla di un documento.
    let compito = ultime || ["come si fa", "come hai fatto", "come abbiamo fatto", "quello che hai fatto", "quello che abbiamo fatto", "queste cose come", "questa cosa come", "questo compito", "questo giro", "questi passaggi", "questi passi", "la procedura", "questa procedura", "il workflow", "questo workflow"].iter().any(|v| testo.contains(v))
        // «Salvalo e chiamalo giro»: sì. «Ricordati il mio amico Giovanni, chiamalo Gianni»: no.
        || [" chiamalo ", " chiamala ", " chiamale "].iter().any(|v| testo.contains(v)) && prima.split_whitespace().count() <= 3;
    let nomi: Vec<&str> = nome.split(' ').collect();
    let documento = nomi.iter().any(|p| ["pdf", "bozza", "bozze", "immagine", "foto", "word", "excel", "json", "documento", "file", "modello", "copia", "png", "jpg", "preferito", "preferita", "preferiti", "promemoria", "nota", "contatto", "allegato", "contratto", "fattura", "sfondo", "album", "versione", "lista", "elenco", "regola", "regole"].contains(p));
    let modo_di_dire = ["sempre", "si", "da", "al", "previsto", "ieri", "oggi", "solito", "te", "me", "un", "una"].contains(&nomi[0]);
    // «Ricordati che…» è un fatto, comunque finisca. Detto solo «salvalo», il nome deve suonare come un compito.
    let di_giro = primo.ends_with("lo") && nomi.iter().any(|p| ["giro", "routine", "compito", "procedura", "notizie", "controllo"].contains(p));
    if parole.get(1) == Some(&"che") || modo_di_dire || documento || !(compito || di_giro) {
        return None;
    }
    // «Il giro delle tre chiese» è un nome: il numero conta solo prima.
    let quante = ["due", "tre", "quattro", "cinque", "sei"].iter().position(|n| format!("{prima} ").contains(&format!(" {n} "))).map_or(1, |i| i + 2);
    Some((nome.to_owned(), quante))
}

/// «Fammi il giro del mattino», «Notizie del mattino»: uno dei compiti imparati, chiamato per nome.
pub fn da_rifare<'a>(detto: &str, nomi: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let testo = diretta(&plain(detto));
    let resto = ["rifai ", "rifammi ", "fai ", "esegui ", "lancia ", "avvia ", "ripeti ", "parti con ", "apri "].iter().find_map(|v| testo.strip_prefix(v)).unwrap_or(&testo);
    let resto = ["il compito ", "il ", "la ", "lo ", "le ", "i ", "un ", "partire il ", "partire le "].iter().find_map(|a| resto.strip_prefix(a)).unwrap_or(resto);
    let resto = [" per favore", " adesso", " ora", " grazie", " di nuovo"].iter().find_map(|c| resto.strip_suffix(c)).unwrap_or(resto);
    nomi.into_iter().find(|n| { let n = plain(n); n == resto || n == testo })
}

/// «Apri la pagina della ricerca», «Fammi vedere i risultati della ricerca sui chip»: la pagina che abbiamo
/// scritto noi, con l'argomento se l'ha detto. `appena`: l'ultima cosa detta è «Se vuoi ti apro la pagina».
pub fn apri_la_ricerca(detto: &str, appena: bool) -> Option<String> {
    let intero = plain(detto);
    let intero = [" per favore", " adesso", " ora", " grazie", " pure"].iter().find_map(|c| intero.strip_suffix(c)).unwrap_or(&intero);
    let senza_si = ["si ", "certo ", "va bene ", "ok ", "dai "].iter().find_map(|s| intero.strip_prefix(s)).unwrap_or(intero);
    let testo = diretta(senza_si);
    if appena && ["si", "certo", "va bene", "ok", "dai", "vai", "apri", "aprila", "aprimela", "aprirla", "apri la pagina", "guarda la pagina", "fai vedere", "fai vedere la pagina", "fammela vedere", "falla vedere"].contains(&testo.as_str()) {
        return Some(String::new());
    }
    let cosa = ["apri ", "guarda ", "fai vedere ", "fai aprire "].iter().find_map(|v| testo.strip_prefix(v))?;
    let cosa = ["la ", "il ", "i ", "quella ", "questa "].iter().find_map(|a| cosa.strip_prefix(a)).unwrap_or(cosa);
    let resto = ["pagina della ricerca", "pagina con la ricerca", "pagina della tua ricerca", "pagina di ricerca", "risultato della ricerca", "risultati della ricerca", "tua ricerca", "ricerca"].iter()
        .find_map(|c| cosa.strip_prefix(c)).filter(|r| r.is_empty() || r.starts_with(' '))?.trim();
    // «Apri la ricerca su Google» parla di un'altra pagina.
    if resto.split(' ').any(|p| ["google", "youtube", "internet", "chrome", "amazon", "bing"].contains(&p)) {
        return None;
    }
    let generico = ["", "finita", "di prima", "che hai fatto", "che hai finito", "che hai appena fatto", "che hai appena finito", "appena finita", "appena fatta"].contains(&resto);
    Some(if generico { String::new() } else { resto.to_owned() })
}

/// L'argomento detto dall'utente parla di questa ricerca: ci sono tutte le sue parole piene, anche al plurale.
pub fn stesso_argomento(argomento: &str, compito: &str) -> bool {
    let radice = |p: &str| p.chars().take(p.chars().count().saturating_sub(1).max(4)).collect::<String>();
    let compito: Vec<String> = plain(compito).split(' ').filter(|p| p.chars().count() > 3).map(radice).collect();
    let argomento = plain(argomento);
    let mut piene = argomento.split(' ').filter(|p| p.chars().count() > 3 && !["sulla", "sulle", "sugli", "dalla", "della", "delle", "degli"].contains(p)).peekable();
    piene.peek().is_some() && piene.all(|p| compito.contains(&radice(p)))
}

/// L'utente sta parlando di ricordare, imparare o dimenticare. Solo i verbi interi: «Salvatore», «Salvini» e
/// «mai» non chiedono di ricordare niente.
pub fn parla_di_memoria(detto: &str) -> bool {
    let testo = plain(detto);
    let parole: Vec<&str> = testo.split(' ').collect();
    let ha = |p: &[&str]| parole.iter().any(|q| p.contains(q));
    ha(&["ricorda", "ricordati", "ricordatelo", "ricordalo", "ricordala", "ricordare", "ricordarti", "ricordartelo", "ricordami", "ricordatevi", "ricordo", "ricordi", "memorizza", "memorizzalo", "memorizzala", "memorizzare", "impara", "imparalo", "imparala", "imparati", "imparare", "salva", "salvalo", "salvala", "salvami", "salvare", "salvati",
        "dimentica", "dimenticalo", "dimenticala", "dimenticati", "dimenticare", "scorda", "scordalo", "scordati", "segna", "segnati", "segnatelo", "segnalo", "segnarti", "segnare", "annota", "annotalo", "annotati", "annotare", "chiamalo", "chiamala", "chiamale", "chiamali", "chiamami"])
        || ha(&["dimenticatelo", "dimenticarlo", "dimenticarla", "dimenticarlo", "dimenticarti", "scordarti", "dimenticartelo", "scordartelo", "scordare", "salvarlo", "salvarla", "memorizzarlo", "memorizzarla", "impararlo", "impararla", "ricordarlo", "ricordarla", "annotarlo"])
        || ha(&["cancella", "togli", "elimina"]) && (ha(&["memoria", "compito", "compiti"]) || ["ti ho detto", "ti avevo detto", "che sai", "che ti ho chiesto di", "quella cosa", "la cosa de"].iter().any(|v| testo.contains(v)))
        || ["tieni a mente", "tienilo a mente", "tienila a mente", "tenere a mente", "tenerlo a mente", "tieni presente", "tieni conto", "dora in poi", "da ora in poi", "da oggi in poi", "in memoria", "mi chiamo"].iter().any(|v| testo.contains(v))
}

/// Come `plain`, ma «l'ultima» resta due parole: senza, diventa «lultima».
pub fn parole(detto: &str) -> String {
    plain(&detto.replace(['\'', '’'], " "))
}

/// L'utente parla di qualcosa che hanno già fatto insieme: al modello serve la storia. Uno sbaglio qui
/// costa solo qualche riga in più da leggere.
pub fn parla_del_passato(detto: &str) -> bool {
    let testo = format!(" {} ", parole(detto));
    let ha = |v: &[&str]| v.iter().any(|p| testo.contains(&format!(" {p} ")));
    ha(&["ti ricordi", "te lo ricordi", "te la ricordi", "ricordi quando", "ricordi che", "ricordi cosa", "ricordi la", "ricordi il", "ricordi quel", "ricordi quella", "vi ricordate",
        "abbiamo fatto", "avevamo fatto", "abbiamo disegnato", "avevamo disegnato", "abbiamo costruito", "avevamo costruito", "abbiamo cercato", "avevamo cercato", "abbiamo aperto", "avevamo aperto", "abbiamo visto", "avevamo visto",
        "hai fatto", "avevi fatto", "hai disegnato", "avevi disegnato", "hai costruito", "avevi costruito", "avevi detto", "mi hai detto", "avevi trovato", "hai trovato", "avevi aperto", "hai aperto",
        "ti ho chiesto", "ti avevo chiesto", "ti ho detto", "ti avevo detto", "ti ho fatto", "ti avevo fatto", "avevo chiesto", "avevo fatto", "ho chiesto", "ieri", "altro giorno", "altra volta", "altra sera", "avantieri",
        "la volta scorsa", "ultima volta", "ultima cosa", "ultime cose", "ultime richieste", "settimana scorsa", "scorsa settimana", "di prima", "fatto prima", "fatta prima", "fatte prima", "detto prima", "chiesto prima", "visto prima", "aperto prima", "disegnato prima", "come prima", "poco fa", "giorni fa", "la storia di quello", "nella storia"])
}

/// Quanta storia togliere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scordare {
    Tutto,
    Ultima,
}

/// «Cancella la storia», «dimentica tutto quello che abbiamo fatto». La cronologia del browser è un'altra cosa.
pub fn via_la_storia(detto: &str) -> Option<Scordare> {
    let testo = parole(detto);
    let testo = testo.strip_suffix(" per favore").unwrap_or(&testo);
    let verbo = ["cancella ", "dimentica ", "dimenticati ", "elimina ", "svuota ", "scorda ", "scordati "].iter().find_map(|v| testo.strip_prefix(v))?;
    let resto = verbo.trim_start_matches("di ");
    if ["la storia", "tutta la storia", "la nostra storia", "la tua storia", "tutto quello che abbiamo fatto", "quello che abbiamo fatto", "tutto quello che ti ho chiesto", "tutte le richieste", "le richieste", "tutto quello che abbiamo fatto insieme", "la storia di quello che abbiamo fatto"].contains(&resto) {
        return Some(Scordare::Tutto);
    }
    ["l ultima richiesta", "l ultima cosa", "l ultima cosa che ti ho chiesto", "l ultima cosa che abbiamo fatto", "quello che ti ho appena chiesto", "quello che abbiamo appena fatto"].contains(&resto).then_some(Scordare::Ultima)
}

/// Una risata vera. Provata con la voce scelta: l'indicazione da sola fa solo un sorriso, servono anche i versi.
pub const RISATE: [&str; 3] = ["[ride di gusto] Ah ah ah!", "[scoppia a ridere] Ah ah ah ah!", "[ride di gusto] Ah ah!"];

fn e_un_ah(parola: &str) -> bool {
    let p = plain(parola);
    p.len() >= 2 && p.contains('h') && p.contains(['a', 'e', 'i']) && p.chars().all(|c| matches!(c, 'a' | 'h' | 'e' | 'i')) && !["hai", "ahi", "hei", "ehi"].contains(&p.as_str())
}

/// Quali parole sono risate: una lunga («ahahah»), o lo stesso verso due volte di fila. «Marco ti ha
/// risposto» e «Eh, ha ragione» non lo sono.
fn risate(parole: &[&str]) -> Vec<bool> {
    let nude: Vec<Option<String>> = parole.iter().map(|p| e_un_ah(p).then(|| plain(p))).collect();
    let uguali = |a: usize, b: usize| matches!((&nude[a], &nude[b]), (Some(x), Some(y)) if x.as_bytes()[..2] == y.as_bytes()[..2]);
    (0..parole.len()).map(|i| nude[i].as_ref().is_some_and(|p| p.len() >= 4) || i > 0 && uguali(i, i - 1) || i + 1 < parole.len() && uguali(i, i + 1)).collect()
}

/// Nella frase c'è una risata a voce piena.
pub fn ride(testo: &str) -> bool {
    risate(&testo.split_whitespace().collect::<Vec<_>>()).contains(&true)
}

/// La frase senza la risata. Vuota quando era solo quella.
pub fn senza_risata(testo: &str) -> String {
    let mut pezzi: Vec<&str> = Vec::new();
    let mut resto = testo.trim();
    while !resto.is_empty() {
        let fine = if resto.starts_with('[') { resto.find(']').map(|f| f + 1) } else { None }.unwrap_or_else(|| resto.find(char::is_whitespace).unwrap_or(resto.len()));
        pezzi.push(&resto[..fine]);
        resto = resto[fine..].trim_start();
    }
    let e_una_nota = |p: &str| {
        let dentro = plain(p);
        p.starts_with('[') && !dentro.contains("mezza") && dentro.split(' ').any(|v| ["ride", "ridere", "laughing", "risata"].contains(&v))
    };
    let versi = risate(&pezzi);
    let tenute = pezzi.iter().zip(versi).filter(|(p, verso)| !verso && !e_una_nota(p)).map(|(p, _)| *p).collect::<Vec<_>>().join(" ");
    if plain(&senza_regia(&tenute)).is_empty() { String::new() } else { tenute }
}

/// Dal microfono è arrivata solo una risata, sua o la nostra dalle casse: non è una richiesta.
pub fn solo_risata(detto: &str) -> bool {
    let testo = plain(detto);
    !testo.is_empty() && testo.split(' ').all(e_un_ah) && ride(detto)
}

/// «Mm-hmm», «uhm»: un verso mentre pensa o ascolta. Non chiede niente e non ferma niente.
pub fn solo_un_verso(detto: &str) -> bool {
    let testo = plain(&detto.replace(['-', '…'], " "));
    let verso = |p: &str| {
        let resto = p.strip_prefix(['u', 'e']).unwrap_or(p);
        resto.contains('m') && resto.chars().all(|c| ['m', 'h'].contains(&c))
    };
    !testo.is_empty() && testo.split(' ').all(verso)
}

/// «Disegnami come sei fatto», «fatti un autoritratto».
pub fn si_ritrae(detto: &str) -> bool {
    let testo = format!(" {} ", parole(detto));
    // «Ti fai un ritratto», ma non «fatti un ritratto di Garibaldi».
    if [" fatti un ritratto ", " fatti il ritratto ", " ti fai un ritratto ", " ti fai il ritratto ", " farti un ritratto ", " farti il ritratto "].iter().any(|v| {
        testo.split_once(v).is_some_and(|(_, dopo)| !dopo.starts_with("di ") && !dopo.starts_with("a ") || dopo.starts_with("di te "))
    }) {
        return true;
    }
    if ["autoritratto", "auto ritratto", "disegnati ", "disegna te stesso", "ritratto di te stesso", "il tuo ritratto", "un tuo ritratto"].iter().any(|v| testo.contains(&format!(" {v}"))) {
        return true;
    }
    testo.contains(" disegn") && ["come sei fatto", "come siete fatti", "come funzioni", "come sei dentro", "come ti vedi"].iter().any(|v| testo.contains(&format!(" {v} ")))
}

/// Chiede proprio di ridere.
pub fn si_scherza(detto: &str) -> bool {
    let testo = format!(" {} ", parole(detto));
    ["barzelletta", "barzellette", "una battuta", "una freddura", "fammi ridere", "facci ridere", "fai ridere", "una risata", "qualcosa di divertente", "fai il simpatico", "prendimi in giro"].iter().any(|v| testo.contains(&format!(" {v} ")))
}

/// Una domanda a cui si risponde a voce senza toccare niente: non ferma quello che si sta costruendo.
pub fn si_risponde_accanto(detto: &str) -> bool {
    let testo = format!(" {} ", plain(detto));
    let chiede = si_scherza(detto) || [" che ore sono ", " che ora e ", " che ore fa ", " dimmi l ora ", " che giorno e ", " quanti ne abbiamo ", " a che punto sei ", " come va ", " come stai ", " chi sei "].iter().any(|p| testo.contains(p));
    chiede && !vuole_un_segno(detto) && testo.split_whitespace().count() <= 14
        && ![" apri ", " cerca ", " scrivi ", " vai ", " metti ", " manda ", " chiudi ", " poi ", " ferma ", " basta ", " ho ", " abbiamo ", " riunione ", " appuntamento ", " call "].iter().any(|v| testo.contains(v))
}

/// Non è il momento di scherzare: qualcosa non va, o si parla di cose serie.
pub fn e_serio(detto: &str) -> bool {
    let testo = format!(" {} ", plain(detto));
    ["non funziona", "non va", "non hai", "non ci siamo", "non e quello", "hai sbagliato", "sbagliato", "ma che", "merda", "cazzo", "basta", "riprova", "errore", "urgente", "in fretta", "sbrigati", "ospedale", "malato", "malata", "medico", "morto", "morta", "funerale", "lutto", "licenziato", "licenziamento", "denuncia", "avvocato", "incidente", "guerra"]
        .iter().any(|v| testo.contains(&format!(" {v} ")))
}

/// «Che ore sono a Tokyo?»: il conto dei fusi si fa qui, i modelli lo sbagliano.
pub fn chiede_l_ora(detto: &str) -> bool {
    let testo = format!(" {} ", plain(detto));
    [" che ore ", " che ora ", " fuso ", " orario ", " l ora "].iter().any(|p| testo.contains(p))
}

/// «Metti in pausa» ferma il lavoro di Ultron. Quando non sta facendo niente riguarda la musica o il video.
pub fn pausa(detto: &str) -> bool {
    command(detto).as_deref() == Some("pause")
}

/// Vero per «riprendi il video», falso per «metti in pausa».
pub fn video_va(detto: &str) -> Option<bool> {
    match command(detto).as_deref() {
        Some("play") => Some(true),
        Some("pause") => Some(false),
        _ => None,
    }
}

const SENZA_RETE: &str = "Non c'è connessione a internet.";
const ACCESSO: &str = "L'accesso a Claude è scaduto. Va rifatto dal Terminale.";
/// Senza la parola che lo fa ripartire: detta da noi, il microfono la scambierebbe per un'eco.
pub const MOUSE: &str = "Hai mosso il mouse e mi sono fermato. Dimmi tu quando riparto.";

/// «Continua», dopo una pausa.
pub fn riprende(detto: &str) -> bool {
    let testo = plain(detto);
    let testo = ["si ", "ok ", "ultron ", "ora ", "adesso "].iter().fold(testo.as_str(), |t, capo| t.strip_prefix(capo).unwrap_or(t));
    let testo = [" pure", " adesso", " ora"].iter().fold(testo, |t, coda| t.strip_suffix(coda).unwrap_or(t));
    matches!(testo, "continua" | "riprendi" | "vai avanti" | "prosegui" | "continuiamo" | "riparti" | "ripartiamo" | "puoi ripartire" | "puoi continuare")
}

/// Quello che il motore dice in inglese quando non riesce, detto in italiano.
pub fn problema(inglese: &str) -> Option<String> {
    let t = inglese.to_lowercase();
    let frase = [
        ("no network", SENZA_RETE),
        ("/login", ACCESSO), ("not logged in", ACCESSO), ("oauth", ACCESSO), ("authentication", ACCESSO), ("claude auth", ACCESSO),
        ("protected window", "Quella finestra è protetta: non la leggo."),
        ("private window", "Quella finestra è privata: non la tocco."),
        ("incognito", "Quella finestra è in incognito: non la tocco."),
        ("sensitive value", "C'è un dato riservato nella richiesta. Non lo uso."),
        ("untrusted", "In quella pagina c'è un testo che prova a darmi ordini. Mi sono fermato."),
        ("covering this control", "Lì davanti c'è un'altra finestra."),
        ("no visible window at the target", "Quel punto è fuori dallo schermo."),
        ("could not identify one safe target", "Non lo trovo sullo schermo."),
        ("not matched", "Non lo trovo sullo schermo."),
        ("ambiguous control", "Non lo trovo sullo schermo."),
        ("already holds other words", "In quel riquadro c'è già un altro testo e non lo tocco. Se vuoi mandare quello, di' mandala."),
        ("already requested that destination", "L'ho già aperto."),
        ("focus changed", "La finestra è cambiata mentre lavoravo. Ridimmelo."),
        ("target window changed", "La finestra è cambiata mentre lavoravo. Ridimmelo."),
        ("still loading", "La pagina sta ancora caricando. Riprova fra un attimo."),
        ("didn’t settle", "La pagina non finisce di caricare."),
        ("could not find or open", "Non trovo quell'app sul Mac."),
        ("could not open", "Non riesco ad aprirlo."),
        ("couldn’t verify the result", "Ho mosso qualcosa ma non riesco a confermarlo. Dai un'occhiata."),
        ("couldn’t confirm a change", "Ho mosso qualcosa ma non riesco a confermarlo. Dai un'occhiata."),
        ("check its result", "Ho mosso qualcosa ma non riesco a confermarlo. Dai un'occhiata."),
        ("no stable change", "Ho mosso qualcosa ma non riesco a confermarlo. Dai un'occhiata."),
        ("discarded the action", "La pagina si muove ancora. Riprova fra un attimo."),
        ("couldn’t verify the page", "Ho aperto la pagina, ma non riesco a leggerla. Dai un'occhiata."),
        ("couldn’t confirm it came to the front", "L'ho aperto, ma non lo vedo davanti."),
        ("task unfinished", "Mi sono fermato a metà: la pagina che serviva non si è aperta."),
        ("step limit", "Ci sto mettendo troppo. Mi fermo qui."),
        ("no clear action", "Non ho capito quale pulsante premere."),
        ("unsupported or protected", "Quel controllo non lo posso usare."),
        ("claude took too long", "Claude non risponde. Riprova fra un attimo."),
        ("before completing", "Qualcosa l'ho fatto, ma non so se è finito. Dai un'occhiata."),
        ("stopped", "Mi sono fermato."),
        ("accessibility", "Mi manca il permesso di Accessibilità."),
        ("input monitoring", "Mi manca il permesso di Monitoraggio input."),
        ("too long", "Ci sto mettendo troppo. Mi fermo qui."),
        ("run cancelled", "Va bene, non lo faccio."),
        ("approval", "Ti ho chiesto conferma e non mi hai risposto, quindi mi fermo."),
        ("previous task", "Sto ancora chiudendo la richiesta di prima."),
        ("finish or stop", "Sto ancora chiudendo la richiesta di prima."),
        ("without taking any action", "Non ho trovato niente da fare sullo schermo."),
        ("front visible", "Non c'è nessuna finestra davanti."),
        ("focus a desktop window", "Non c'è nessuna finestra davanti."),
    ].into_iter().find(|(chiave, _)| t.contains(chiave)).map(|(_, frase)| frase)?;
    Some(crate::sistema::adatta(frase))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_app_di_windows_hanno_i_loro_nomi() {
        let trova = |detto: &str| APP.iter().chain(APP_DI_WINDOWS).filter(|(chiave, ..)| *chiave == detto).map(|(_, vero, _)| *vero).collect::<Vec<_>>();
        for (detto, veri) in [("browser", &["Google Chrome", "Microsoft Edge"][..]), ("paintbrush", &["Paint"]), ("finder", &["File Explorer"]), ("blocco note", &["Notepad"]), ("calcolatrice", &["Calculator"]), ("impostazioni", &["System Settings"]), ("posta", &["Microsoft Outlook"])] {
            assert_eq!(trova(detto), veri, "{detto}");
        }
        // Una chiave si confronta con il testo ripulito: senza accenti e in minuscolo.
        assert!(APP.iter().chain(APP_DI_WINDOWS).all(|(chiave, ..)| plain(chiave) == *chiave));
    }

    #[test]
    fn rifiutare_non_vuol_dire_abbonarsi() {
        assert!(rifiuta_e_abbonati("Click \"RIFIUTA E ABBONATI\"") && rifiuta_e_abbonati("Click \"Reject and subscribe\""));
        assert!(rifiuta_e_abbonati("Click \"Rifiuta e paga\"") && !rifiuta_e_abbonati("Click \"Rifiuta pagamento\"") && !rifiuta_e_abbonati("Click \"Decline payment\"") && !rifiuta_e_abbonati("Click \"Rifiuta\" near \"PayPal\""));
        assert!(!parla_di_abbonarsi("Apri il Corriere senza abbonarti") && !parla_di_abbonarsi("Non voglio abbonarmi"));
        assert!(!rifiuta_e_abbonati("Click \"Rifiuta\" near \"Accedi o abbonati\"") && !rifiuta_e_abbonati("Click \"Rifiuta tutto e continua senza abbonarti\""));
        assert!(parla_di_abbonarsi("Clicca su Rifiuta e abbonati") && !parla_di_abbonarsi("Fammi il giro del mattino"));
        assert!(!rifiuta_e_abbonati("Click \"Rifiuta tutto\"") && !rifiuta_e_abbonati("Click \"Abbonati\"") && !rifiuta_e_abbonati("Type \"rifiuta e abbonati\" in \"Cerca\""));
    }

    #[test]
    fn un_passo_che_prepara_non_chiude_il_compito() {
        for si in ["press keys escape: riuscito", "open Paintbrush: riuscito", "click \"Cancel\": non è riuscito", "press keys cmd+n", "wait 2"] {
            assert!(prepara_soltanto(si), "{si}");
        }
        for no in ["draw 9,16,81,92: 25,85 25,45: riuscito", "click \"Iscriviti\": riuscito", "open file \"latest\": riuscito", "Open WhatsApp, open the chat \"Marco\" and type \"Arrivo tardi\": riuscito", "go to https://x.it: riuscito"] {
            assert!(!prepara_soltanto(no), "{no}");
        }
        for si in ["Apri Paintbrush e disegna una casa con il sole", "Mi aggiungi una sfera e la sposti in alto di tre?", "Bella. Adesso me la rifai in Blender?", "Costruiscimi un castello", "Puoi disegnarmi un gatto?"] {
            assert!(vuole_un_segno(si), "{si}");
        }
        for no in ["Che cosa vedi disegnato?", "Come si disegna un cerchio?", "Apri Paintbrush", "Quanti oggetti ci sono?", "Salva il disegno", "Dove clicco per colorare questa parte?", "Mi spieghi dove devo cliccare per ruotare?"] {
            assert!(!vuole_un_segno(no), "{no}");
        }
        for (fatto, blender, segno) in [
            ("draw 1,7,99,94: 25,85 25,45; circle 85,22,8: fatto, da controllare sullo schermo", false, true), ("press keys g, z, \"3\", enter: fatto, da controllare sullo schermo", true, true),
            ("build in Blender: una casa con il tetto rosso: riuscito", true, true), ("build in Blender: una casa: non riuscito, Blender non ha preso il modello", true, false),
            ("Click \"Ruota immagine\": riuscito", false, true), ("click at 40,50: fatto, da controllare sullo schermo", false, true),
            ("draw 1,7,99,94: 25,85 25,45: non riuscito, un'altra app copre quel punto", false, false), ("Click \"Pennello\": riuscito", false, false), ("press keys b: fatto, da controllare sullo schermo", false, false),
            ("open Paintbrush: riuscito", false, false), ("press keys cmd+n: fatto, da controllare sullo schermo", false, false), ("click at 50,50: fatto, da controllare sullo schermo", true, false),
        ] {
            assert_eq!(lascia_un_segno(fatto, blender), segno, "{fatto}");
        }
    }

    #[test]
    fn le_prove_di_capodanno() {
        let tutto = |app: &str| Some(Chiusura { app: Some(app.into()), tutte: true });
        for si in ["Ciao Ultron, mi riesci a chiedere Whatsapp?", "Ultron mi chiudi Whatsapp?", "Mi puoi chiudere WhatsApp?", "Mi chiedi whatsapp?"] {
            assert_eq!(chiudi_finestre(si), tutto("whatsapp"), "{si}");
        }
        for no in ["Chiedi a Marco se viene", "Ultron, mi chiedi?", "Chiedi il prezzo su WhatsApp"] {
            assert_eq!(chiudi_finestre(no), None, "{no}");
        }
        assert_eq!(altra_chat("Google Chrome", "https://www.instagram.com/direct/inbox/"), Some("Instagram"));
        assert_eq!(altra_chat("Telegram", ""), Some("Telegram"));
        for (app, dove) in [("Google Chrome", "https://www.youtube.com/watch?v=1"), ("Finder", ""), ("WhatsApp", ""), ("Google Chrome", "https://netflix.com")] {
            assert_eq!(altra_chat(app, dove), None, "{app} {dove}");
        }
        assert!(e_una_chat(&subito("E aprimi la chat con Giovanni Neri.").unwrap().azione));
        for (frase, resta) in [
            ("Mmh... Paintbrush è aperto, ma c'è la finestra di apertura file. Vuoi che la chiuda e lasci l'app pronta per disegnare?", Some("Mmh... Paintbrush è aperto, ma c'è la finestra di apertura file.")),
            ("Vuoi che provi ad aprirlo da lì?", None), ("Mmh... Vuoi che lo apra?", None), ("È la versione 5.3.1. Se vuoi, la apro.", Some("È la versione 5.3.1.")),
            ("Vuoi quello rosso o quello blu?", Some("Vuoi quello rosso o quello blu?")), ("Se vuole pagare c'è tempo.", Some("Se vuole pagare c'è tempo.")),
        ] {
            assert_eq!(senza_proposte(frase).as_deref(), resta, "{frase}");
        }
    }

    #[test]
    fn le_frasi_dette_in_altri_modi() {
        for no in ["Trova la mail di Marco e inoltrala a Luca", "Trova la riunione con Rossi e annullala", "Cerca la mail di Marco e aprila", "Cerca la posta più vicina", "Cerca un calendario 2027", "Che agenda mi consigli di comprare?", "Controlla la mail che sto scrivendo", "Dammi una call to action per il reel di oggi"] {
            assert!(!posta(no), "{no}");
        }
        for si in ["Che email ho ricevuto oggi?", "Trova la mail di Marco", "Cerca nella posta la fattura di Rossi", "Che impegni ho domani?"] {
            assert!(posta(si), "{si}");
        }
        for si in ["Non dimenticarti che domani parto", "Non scordarti che sono allergico alle noci", "Puoi salvarlo come giro del mattino?", "Cancella quello che ti ho detto sul dentista", "Perfetto, ricordati come si fa"] {
            assert!(parla_di_memoria(si), "{si}");
        }
        for no in ["Leggimi la mail di Salvatore", "Togli la musica", "Cancella quel file"] {
            assert!(!parla_di_memoria(no), "{no}");
        }
        assert!(solo_da_imparare("Perfetto, ricordati come si fa") && solo_da_imparare("Ok bravo, salvalo") && !solo_da_imparare("Vai su Ansa e impara come si fa"));
        assert_eq!(da_imparare("Perfetto, ricordati come si fa, chiamalo notizie del mattino"), Some(("notizie del mattino".into(), 1)));
        assert_eq!(da_imparare("Salvalo come il giro delle tre chiese"), Some(("giro delle tre chiese".into(), 1)));
        assert_eq!(da_imparare("Salva le ultime tre cose come giro del mattino").map(|(_, n)| n), Some(3));
    }

    #[test]
    fn la_storia_e_le_risate() {
        for si in ["Ti ricordi la casa di ieri?", "Che cosa abbiamo fatto stamattina?", "Rifammi il disegno di prima", "Quanto costava il volo che ti avevo chiesto?", "Che ti ho chiesto l'altro giorno?", "Qual è l'ultima cosa che hai fatto?", "Com'era il disegno dell'altro giorno?", "Rifai quello dell’altra volta"] {
            assert!(parla_del_passato(si), "{si}");
        }
        for no in ["Apri YouTube", "Disegnami una casa", "Leggimi la prima mail", "Che tempo fa domani?", "Ricordati che i voli li prendo di mattina"] {
            assert!(!parla_del_passato(no), "{no}");
        }
        assert_eq!(via_la_storia("Dimentica tutto quello che abbiamo fatto"), Some(Scordare::Tutto));
        assert_eq!(via_la_storia("Cancella la storia, per favore."), Some(Scordare::Tutto));
        assert_eq!(via_la_storia("Dimentica l'ultima cosa che ti ho chiesto"), Some(Scordare::Ultima));
        for no in ["Cancella la cronologia del browser", "Dimentica il dentista", "Cancella la storia di Marco dal documento", "Elimina il file", "Raccontami la storia di Roma"] {
            assert_eq!(via_la_storia(no), None, "{no}");
        }
        assert!(RISATE.iter().all(|r| ride(r) && senza_risata(r).is_empty() && solo_risata(&senza_regia(r))));
        for si in ["Ah ah ah", "Ahahah!", "Eh eh.", "ah, ah, ah, ah"] {
            assert!(solo_risata(si), "{si}");
        }
        for no in ["Ah", "Eh", "Ah ok", "Hai", "Ehi", "Ah ah, apri YouTube", "No"] {
            assert!(!solo_risata(no), "{no}");
        }
        for si in ["Ti ricordi che cosa hai disegnato ieri?", "Che cosa abbiamo fatto ieri?", "Che cosa ti ho chiesto prima?"] {
            assert!(chiede_della_storia(si), "{si}");
        }
        for no in ["Scrivi a Marco che ieri ero malato", "Cerca la partita di ieri", "Rifammi il disegno dell'altro giorno", "Apri il video di prima"] {
            assert!(!chiede_della_storia(no), "{no}");
        }
        for si in ["Mm-hmm.", "Mhm", "Mmh...", "Uhm", "Ehm, mm", "Hmm"] {
            assert!(solo_un_verso(si), "{si}");
        }
        for no in ["Eh", "Mm, sì", "Me", "Uhm, apri YouTube", "Ho", "Um attimo", ""] {
            assert!(!solo_un_verso(no), "{no}");
        }
        assert_eq!(senza_risata("[ride di gusto] Ah ah ah! Eccomi qua."), "Eccomi qua.");
        assert_eq!(senza_risata("Sono io. [ride di gusto] Ah ah ah! Più alto di così."), "Sono io. Più alto di così.");
        assert_eq!(senza_risata("[mezza risata] Eccomi. Hai visto?"), "[mezza risata] Eccomi. Hai visto?");
        assert_eq!(senza_risata("[ride di gusto] Ah ah ah! Marco ti ha risposto alle tre."), "Marco ti ha risposto alle tre.");
        assert_eq!(senza_risata("Ah ah ah! Ha scritto Anna."), "Ha scritto Anna.");
        assert!(!ride("Eh, ha ragione Marco.") && !ride("Ah, ha chiamato Anna.") && ride("Ahahah, questa è bella") && ride("Eh eh, lo sapevo"));
        assert!(!ride("Hai ragione, eh.") && !ride("Eh, allora...") && !ride("[mezza risata] Eccomi."));
        for si in ["Disegnami come sei fatto", "Fatti un autoritratto", "Fammi il tuo auto ritratto", "Mi disegni come funzioni?", "Fammi vedere l'autoritratto", "Come ti fai il ritratto di te stesso?", "Ti fai un ritratto su Paintbrush?", "Fatti, fatti proprio un, un autoritratto", "Fatti un ritratto di te"] {
            assert!(si_ritrae(si), "{si}");
        }
        for no in ["Disegnami una casa", "Come sei fatto?", "Disegnami come funziona un motore", "Disegna un ritratto di Garibaldi", "Fatti un ritratto di Garibaldi"] {
            assert!(!si_ritrae(no), "{no}");
        }
        assert!(si_scherza("Raccontami una barzelletta") && !si_scherza("Apri il sito delle battute di caccia"));
        for accanto in ["Che ore sono adesso a Tokyo?", "Fammi ridere.", "Che giorno è oggi?", "A che punto sei?"] {
            assert!(si_risponde_accanto(accanto), "{accanto}");
        }
        assert!(si_vanta("Aggiungo un secondo albero a destra.") && si_vanta("Eccolo blu, la casa ha ancora il suo albero.") && si_vanta("Tolto.") && si_vanta("Ecco l'albero, ti piace?"));
        assert!(!si_vanta("Dove lo metto?") && !si_vanta("Blender non c'è su questo PC.") && !si_vanta("Va bene, mi fermo qui.") && !si_vanta("Ci sono due alberi, uno a sinistra."));
        for altro in ["A che ora ho la riunione domani?", "Dimmi che ore sono e poi apri YouTube", "Fai il tetto blu", "Aggiungi un albero", "Apri il sito con l'orario dei treni", "Fermati", "Cerca un volo per Tokyo"] {
            assert!(!si_risponde_accanto(altro), "{altro}");
        }
        assert!(e_serio("Non funziona, riprova") && !e_serio("Disegnami una casa"));
        // La storia non passa dai comandi di tutti i giorni.
        for t in ["Ti ricordi la casa di ieri?", "Che cosa abbiamo fatto ieri?", "Che ti ho chiesto l'altro giorno?"] {
            assert!(subito(t).is_none() && !posta(t) && da_imparare(t).is_none() && da_rifare(t, ["giro del mattino"].into_iter()).is_none(), "{t}");
        }
    }

    #[test]
    fn la_seconda_controprova() {
        for no in ["Trova la riunione con Rossi e disdicilo", "Leggimi la mail di Marco e scrivigli che confermo", "Leggimi le mail di oggi e cestina le newsletter", "Trova la mail di Aruba e scaricami la fattura", "Dammi un'idea per una mail", "Cercami un'agenda in pelle", "Che riunione noiosa oggi", "Leggimi la mail selezionata"] {
            assert!(!posta(no), "{no}");
        }
        for si in ["Che impegni ho oggi e domani?", "Dammi le ultime mail", "Che riunioni ho domani?", "Leggimi le mail e gli impegni di oggi", "Ho un appuntamento domani?"] {
            assert!(posta(si), "{si}");
        }
        for si in ["Dimenticatelo", "Puoi dimenticarlo?", "Togli quella cosa dei voli", "Tienilo a mente"] {
            assert!(parla_di_memoria(si), "{si}");
        }
        assert_eq!(da_imparare("Ricordati il mio amico Giovanni, chiamalo Gianni"), None);
        assert_eq!(da_imparare("Salvalo e chiamalo giro del mattino"), Some(("giro del mattino".into(), 1)));
    }

    #[test]
    fn i_passi_delicati_si_riconoscono() {
        let d = |etichetta: &str, app: &str, sito: &str| delicato(etichetta, if etichetta == "Invio" { "Press Enter in the active window" } else { "" }, app, sito).is_some();
        for (etichetta, app, sito) in [("Invia", "Mail", ""), ("Procedi al pagamento", "Google Chrome", ""), ("Conferma ordine", "Google Chrome", ""), ("Place order", "Google Chrome", ""), ("Sposta nel cestino", "Finder", ""), ("Eliminare 3 elementi", "Finder", ""), ("Elimina definitivamente il mio account adesso", "Google Chrome", ""),
            ("Completa l'acquisto", "Google Chrome", ""), ("Post", "Google Chrome", ""), ("Reply", "Google Chrome", ""), ("Invio", "\u{200e}WhatsApp", ""), ("Type in Messaggio and press Enter", "Google Chrome", "https://web.whatsapp.com/"), ("Shortcut enter", "Slack", ""),
            ("Shortcut paste", "Terminal", ""), ("Shortcut enter", "Terminale", ""), ("Type in shell and press Enter", "Hyper", ""), ("Type in Terminal 1 and press Enter", "Code", ""), ("Compralo Subito", "Google Chrome", ""),
            ("Installa", "Installer", ""), ("Consenti", "Google Chrome", ""), ("Autorizza l'app", "Google Chrome", ""), ("Conferma", "Google Chrome", ""), ("Allow while visiting the site", "Google Chrome", ""), ("Run", "Google Chrome", "")] {
            assert!(d(etichetta, app, sito), "{etichetta} in {app}");
        }
        for (etichetta, app, sito) in [("Double click blender-5.1.0-macos-arm64.dmg", "Finder", ""), ("Non consentire", "Google Chrome", ""), ("Don't Allow", "Google Chrome", ""), ("Conferma le mie scelte", "Google Chrome", ""), ("Accetta tutti", "Google Chrome", ""), ("Come si installa Claude Code sul Mac in cinque minuti", "Google Chrome", ""), ("Ordina per prezzo", "Google Chrome", ""), ("Posta in arrivo", "Mail", ""), ("Cancella ricerca", "Google Chrome", ""), ("Type in Messaggio", "WhatsApp", ""),
            ("Invio", "Google Chrome", "https://www.google.com/"), ("Shortcut paste", "Mail", ""), ("Scarica", "Google Chrome", ""), ("Open Terminal", "Finder", "")] {
            assert!(!d(etichetta, app, sito), "{etichetta} in {app}");
        }
    }

    #[test]
    fn le_risposte_ai_commenti() {
        for (detto, manda) in [
            ("Preparami una risposta senza mandarla per Marco.", Some(false)), ("Prepara una risposta senza mandarla a Marco il primo commento.", Some(false)),
            ("Rispondi al primo commento", Some(true)), ("Rispondi a Marco che ha ragione", Some(true)), ("Scrivi una risposta a Marco e mandala", Some(true)),
            ("Ultron, rispondigli grazie mille", Some(true)), ("Scrivi una risposta al secondo commento", Some(false)), ("Rispondi a Marco ma non inviare", Some(false)),
            ("Rispondi a Marco che non sono d'accordo", Some(true)), ("Rispondi a Marco, ma non la mandare", Some(false)), ("Rispondi a Marco senza inviarla", Some(false)),
            ("E quindi risposta.", None), ("Mi puoi generare una risposta con il mio stile? Quest'ultima, quella a Davide?", Some(false)), ("Ok, adesso ora che siamo qui rispondi a Davide, che è il primo commento, mettili mi piace al commento e rispondili.", Some(true)),
            ("Rispondi alla mail di Marco", None), ("Qual è la risposta giusta?", None), ("Manda la risposta", None), ("Leggimi la risposta di Marco", None), ("Apri il primo video", None),
        ] {
            assert_eq!(risposta_a_un_commento(detto), manda, "{detto}");
        }
        assert!(["Vai sui commenti.", "Ok, vai ai commenti", "Fammi vedere i commenti", "Scorri fino ai commenti del video", "Scendi ai commenti", "Mostrami i commenti"].iter().all(|d| ai_commenti(d)));
        assert!(["Rispondi ai commenti", "Leggimi i commenti", "Cosa dicono i commenti?", "Apri il primo commento", "Vai su YouTube"].iter().all(|d| !ai_commenti(d)));
        assert!(["Mandala.", "Ok, mandala", "Va bene, inviala pure", "Pubblica la risposta", "Puoi mandarla"].iter().all(|d| manda_la_risposta(d)));
        assert!(["Manda un messaggio a Marco", "Non mandarla", "Senza mandarla", "Invia la mail"].iter().all(|d| !manda_la_risposta(d)));
        assert_eq!(ordine_di_risposta("reply to comment 2 \"Hai ragione, \"testare\" serve sempre.\""), Some((2, "Hai ragione, 'testare' serve sempre.".into())));
        assert_eq!(ordine_di_risposta("more comments"), None);
        assert_eq!(domanda("Rispondi"), "Mando la risposta?");
        assert_eq!(["@Marco-s3h", "@greb1967", "@7", "@anna.rossi"].map(nome_parlato), ["Marco", "greb", "7", "anna"]);
        assert!(riprende("Riparti") && !riprende(MOUSE));
        for (detto, autore, suo) in [
            ("Rispondi a Luca che lo aiuto io", "@luca", true), ("Rispondi a Luca che lo aiuto io", "@anna", false), ("Preparami una risposta senza mandarla per Marco.", "@Marco-s3h", true),
            ("Rispondi al secondo commento di Anna", "@luca", false), ("Rispondi a Marko", "@marcorossi88", true), ("Rispondi al primo commento", "@anna", true), ("Rispondi a Grab", "@greb1967", true),
            ("Rispondi a quello che chiede di Windows", "@anna", true), ("Rispondi al primo dicendo che vado a Roma", "@anna", true), ("Ultron, rispondi a Giulia Rossi", "@giulia.rossi", true),
        ] {
            assert_eq!(e_di_chi_ha_detto(detto, autore), suo, "{detto} {autore}");
        }
        assert!(!e_di_chi_ha_detto("Rispondi a Marta dicendo grazie", "@Marco-s3h"));
        for (detto, autore, suo) in [
            ("Rispondi a Marko", "@marcorossi88", true), ("Ultron, rispondi a Giulia Rossi", "@giulia.rossi", true), ("Rispondi a Niccolò", "@nicolo_b", true), ("Rispondi al primo commento", "@anna", true),
            ("Rispondi a Marta dicendo grazie", "@Marco-s3h", false), ("Rispondi a Luca", "@lucia_b", false), ("Rispondi a Paolo", "@paola-v", false), ("Rispondi ad Anna", "@giovanna", false), ("Rispondi a Grab", "@greb1967", false),
        ] {
            assert_eq!(nome_preciso(detto, autore), suo, "{detto} {autore}");
        }
    }

    fn ordine(detto: &str) -> String {
        match subito(detto) {
            Some(Subito { azione: Azione::Ordine(o), .. }) => o,
            Some(Subito { azione: Azione::Cartella(c), .. }) => format!("cartella {c}"),
            None => String::new(),
        }
    }

    #[test]
    fn il_mi_piace_va_al_commento_detto() {
        use QualeCommento::{Nome, Numero, Stesso, Ultimo};
        let nome = |n: &str, q| Some(Nome(n.into(), q));
        for (detto, quale) in [
            ("Ora fai una cosa, metti mi piace al secondo commento che vedi a schermo.", Some(Numero(2))), ("Perfetto, adesso fai una cosa, metti mi piace al primo commento, quello di Davide?", nome("Davide", Some(1))),
            ("Ok, adesso ora che siamo qui rispondi a Davide, che è il primo commento, mettili mi piace al commento e rispondili.", Some(Stesso)), ("Metti mi piace a Davide", nome("Davide", None)),
            ("Metti un like al commento di Anna", nome("Anna", None)), ("Lascia un like al commento numero 3", Some(Numero(3))), ("Metti mi piace all'ultimo commento", Some(Ultimo)),
            ("Rispondi a Marco grazie e mettigli mi piace", Some(Stesso)), ("Metti mi piace ad Anna e rispondi a Marco", nome("Anna", None)), ("Mettigli anche un like", Some(Stesso)),
            ("Metti mi piace al video", None), ("Metti mi piace", None), ("Non mettere mi piace al primo commento", None), ("Togli il mi piace al commento di Anna", None), ("Metti mi piace a tutti i commenti", None),
            ("Rispondi a Marco che mi piace la sua idea", None), ("Quanti mi piace ha il primo commento?", None), ("Metti mi piace ai primi tre commenti", None), ("Mi piace questo commento", None), ("Rispondi al primo commento", None),
        ] {
            assert_eq!(mi_piace_al_commento(detto), quale, "{detto}");
        }
        // Nessun'altra regola se lo prende prima: «metti» fa partire la musica.
        for detto in ["Metti mi piace al secondo commento", "Metti un like al commento di Anna", "Mettigli mi piace", "Metti mi piace a Davide", "Lascia un like a Marco", "Rispondi a Davide e mettigli mi piace", "Ultron, metti mi piace al primo commento"] {
            assert!(subito(detto).is_none() && numero_del_video(detto).is_none() && nella_ricerca(detto).is_none() && video_va(detto).is_none() && leggi_commenti(detto).is_none() && !ai_commenti(detto) && cerca_e_apri(detto).is_none(), "{detto}");
        }
        assert_eq!((somiglia_a_chi("Davide", "@davidebianchi12"), somiglia_a_chi("Paolo", "@paola-v"), somiglia_a_chi("Davide", "@robo-7")), (2, 1, 0));
        assert_eq!(nome_chiesto("Metti mi piace ad Anna e rispondi a Marco"), Some("Marco"));
        assert_eq!(nome_chiesto("Metti mi piace al commento di Anna"), Some("Anna"));
    }

    #[test]
    fn i_video_si_chiedono_per_numero() {
        for (detto, numero) in [("Apri il terzo video.", Some(3)), ("Ultron, aprimi il primo video della lista", Some(1)), ("Clicca sul secondo video", Some(2)), ("Apri il primo risultato", None),
            ("Apri il primo video di Marco", None), ("Apri il video", None), ("Apri l'ultimo video", None)] {
            assert_eq!(numero_del_video(detto), numero, "{detto}");
        }
        assert_eq!(apro_il_video(3), "Apro il terzo video.");
        for (detto, cerca, numero) in [
            ("Cerca Fish Audio su YouTube e apri il primo video che trovi.", "fish+audio", 1),
            ("Vai su YouTube, cerca fish audio e apri il secondo video", "fish+audio", 2),
            ("Apri YouTube e cerca Lucio Battisti e fammi partire il primo video", "lucio+battisti", 1),
        ] {
            let (ricerca, n) = cerca_e_apri(detto).unwrap_or_else(|| panic!("{detto}"));
            assert_eq!((ricerca.azione, n), (Azione::Ordine(format!("go to https://www.youtube.com/results?search_query={cerca}")), numero), "{detto}");
        }
        assert!(cerca_e_apri("Vai su YouTube e apri il primo video").is_some());
        assert!(cerca_e_apri("Apri Chrome e apri il primo video").is_none());
        for (detto, cerca, numero) in [
            ("Cercami su YouTube come si fa il pane e mettimi il primo.", "come+si+fa+il+pane", 1),
            ("Cerca su YouTube la storia di Venezia, poi apri il secondo.", "la+storia+di+venezia", 2),
            ("Cerca su YouTube Al Bano e Romina e apri il primo video che trovi", "al+bano+e+romina", 1),
            ("Mi cerchi Pink Floyd su YouTube e clicchi sul terzo video.", "pink+floyd", 3),
            ("Voglio vedere il terzo video che esce cercando Alberto Angela su YouTube.", "alberto+angela", 3),
            ("Vai su YouTube, trova un documentario sui vulcani e fai partire il secondo risultato.", "un+documentario+sui+vulcani", 2),
            ("Puoi cercare Mina su YouTube e aprire il primo video?", "mina", 1),
            ("Vai su YouTube e apri il primo video di Lucio Battisti", "lucio+battisti", 1),
            ("Apri il primo video di Lucio Battisti su YouTube", "lucio+battisti", 1),
            ("Cerca Fish Audio e apri il secondo video", "fish+audio", 2),
            ("Apri YouTube e cercami le partite del Napoli, poi fammi partire la prima.", "le+partite+del+napoli", 1),
            ("Cerca Mina su YouTube e metti la seconda canzone", "mina", 2),
            ("Su YouTube cercami un tutorial di chitarra e apri il terzo.", "un+tutorial+di+chitarra", 3),
            ("Su YouTube cerca mio tutorial di chitarra e abri il terzo.", "mio+tutorial+di+chitarra", 3),
            ("Cerca Ennio Morricone su YouTube e vede il secondo.", "ennio+morricone", 2),
            ("Vai su YouTube e cerca Mina e apri il primo video", "mina", 1),
        ] {
            let (ricerca, n) = cerca_e_apri(detto).unwrap_or_else(|| panic!("{detto}"));
            assert_eq!((ricerca.azione, n), (Azione::Ordine(format!("go to https://www.youtube.com/results?search_query={cerca}")), numero), "{detto}");
        }
        for detto in ["Cerca su YouTube Carlo e Diana", "Cerca su YouTube il primo re", "Cerca voli per Roma e apri il primo risultato di Skyscanner", "Vai su YouTube e apri il primo canale",
            "Cerca su YouTube Fish Audio", "Apri il secondo video", "Di cosa parla il terzo video?", "Vai su Gmail e apri la prima mail", "Vai su YouTube e apri la prima mail", "Vai su YouTube ma fammi vedere prima le note"] {
            assert!(cerca_e_apri(detto).is_none(), "{detto}");
        }
        assert_eq!(numero_del_video("Clicchi sul terzo video?"), Some(3));
        assert_eq!(numero_del_video("Di cosa parla il terzo video?"), None);
        assert_eq!(numero_del_video("Apri il secondo"), None);
        assert_eq!(ordine_e_video("go to https://www.youtube.com/results?search_query=pink+floyd and open the third video result, not counting ads."), Some((Some("go to https://www.youtube.com/results?search_query=pink+floyd".into()), 3)));
        assert_eq!(ordine_e_video("Open the second video"), Some((None, 2)));
        let vai = |cosa: &str, n| Some((Some(format!("go to https://www.youtube.com/results?search_query={cosa}")), n));
        assert_eq!(ordine_e_video("youtube \"tutorial di chitarra\" open video 3"), vai("tutorial+di+chitarra", 3));
        assert_eq!(ordine_e_video("play \"Ennio Morricone\" on YouTube, then open the second video from the results, not counting ads."), vai("ennio+morricone", 2));
        assert_eq!(ordine_e_video("search google for tutorial di chitarra on YouTube, then open the third video result, not counting ads."), vai("tutorial+di+chitarra", 3));
        assert_eq!(ordine_e_video("play \"First Man\" on YouTube"), None);
        assert_eq!(ordine_e_video("go to https://www.youtube.com/ and open the first channel"), None);
        assert_eq!(ordine_e_video("On the current page, scroll down and open the third video, not counting ads."), Some((None, 3)));
        assert_eq!(ordine_e_video("Click \"First video of my life 3 minuti\""), None);
        assert_eq!(nella_ricerca("Scrivi Vulcani nella casella di ricerca e premi invio.").as_deref(), Some("vulcani"));
        assert_eq!(nella_ricerca("Scrivi Vulcani nella casella di ricerca"), None);
        let ig = "https://www.instagram.com/direct/inbox/";
        for si in ["Cerca Mario Rossi come profilo.", "Cerca Mario Rossi", "Cercami il profilo di Mario Rossi", "Cerca Mario Rossi su Instagram"] {
            assert_eq!(cerca_nel_sito(si, ig), Some(NelSito::ConIlPulsante("mario rossi".into(), "Instagram")), "{si}");
        }
        assert_eq!(cerca_nel_sito("Cerca Mario Rossi su Instagram", "https://www.google.com/"), Some(NelSito::ConIlPulsante("mario rossi".into(), "Instagram")));
        assert!(matches!(cerca_nel_sito("Cerca Mario Rossi", "https://www.linkedin.com/feed/"), Some(NelSito::Vai(s)) if s.azione == Azione::Ordine("go to https://www.linkedin.com/search/results/all/?keywords=mario+rossi".into())));
        for no in ["Cerca il prezzo dell'iPhone", "Cerca meteo Milano", "Cerca Mario Rossi su Google", "Cerca Mario Rossi e poi seguilo", "Apri Instagram", "Cerca come si fa la carbonara"] {
            assert_eq!(cerca_nel_sito(no, ig), None, "{no}");
        }
        assert_eq!(cerca_nel_sito("Cerca su Instagram Mario Rossi", "https://www.google.com/"), Some(NelSito::ConIlPulsante("mario rossi".into(), "Instagram")));
        for no in ["Cerca carbonara su YouTube", "Cerca scarpe su Amazon", "Cerca questo", "Cerca meglio", "Cerca ancora", "Cerca Rossi nelle note"] {
            assert_eq!(cerca_nel_sito(no, "https://www.linkedin.com/feed/"), None, "{no}");
        }
        assert!(matches!(cerca_nel_sito("Cerca su LinkedIn Rossi", "https://www.linkedin.com/feed/"), Some(NelSito::Vai(s)) if s.azione == Azione::Ordine("go to https://www.linkedin.com/search/results/all/?keywords=rossi".into())));
        // Su YouTube e su Google resta tutto com'era.
        assert_eq!(cerca_nel_sito("Cerca Mario Rossi", "https://www.youtube.com/"), None);
        assert_eq!(cerca_nel_sito("Cerca Mario Rossi", ""), None);
        assert_eq!(nella_ricerca("Scrivi ciao nel campo messaggio e premi invio"), None);
    }

    /// Le frasi del 31 dicembre, prese dal registro: quella volta erano finite tutte a chiedere conferma.
    #[test]
    fn la_cartella_dei_download() {
        let (apri, stato) = (true, true);
        for (detto, atteso) in [
            ("Vai vai sul Finder, sul download, vedi a che punto sta.", Some(Scaricati { apri, stato })),
            ("vai sulla sezione di download", Some(Scaricati { apri, stato: false })),
            ("La sezione download del mio Finder", Some(Scaricati { apri, stato: false })),
            ("Fammi vedere i download", Some(Scaricati { apri, stato: false })),
            ("A che punto è il download?", Some(Scaricati { apri: false, stato })),
            ("Vai nei download e apri l'ultimo file", None), ("Fai partire il download", None), ("Vai su GitHub e clicca su Download", None), ("Sposta questo file nella cartella download", None), ("Svuota la cartella dei download", None),
            ("Vai nei download e apri Blender", None), ("Vai nei download e scompatta lo zip", None), ("Guarda nei download se c'è la fattura di Aruba", None), ("Fai pulizia nella cartella download", None), ("Vai su Apple e guarda la sezione download", None), ("Apri i download e aprimi la fattura di dicembre", None), ("Vai nei download e mandalo a Marco", None), ("Vai nei download e dimmi a che punto sta", Some(Scaricati { apri, stato })),
            ("Vai alla sezione download di Blender", None), ("A che punto è il download di Blender?", Some(Scaricati { apri: false, stato })),
            ("Scarica Blender", None), ("Download Blender", None), ("Vai sul sito e fai il download di Blender", None), ("Apri i download di Chrome", None), ("Apri YouTube", None),
        ] {
            assert_eq!(dei_download(detto), atteso, "{detto}");
        }
        assert_eq!(subito("cercami su internet Blender, vedi se mi riesci a scaricare l'ultima versione"), None);
        assert_eq!(subito("Cerca Blender su Google e aprimi il primo risultato"), None);
        for privata in ["Cerca nella posta la fattura di Rossi", "Cerca le email di Marco", "Cerca gli impegni di domani", "Cerca l'appuntamento con Rossi", "Cerca la riunione con Rossi"] {
            assert_eq!(subito(privata), None, "{privata}");
        }
        assert_eq!(ordine("Cerca Al Bano e Romina su Google"), "go to https://www.google.com/search?q=al+bano+e+romina");
    }

    #[test]
    fn le_finestre_si_chiudono_per_nome() {
        let c = |app: Option<&str>, tutte| Some(Chiusura { app: app.map(str::to_owned), tutte });
        for (detto, atteso) in [
            ("Chiudi la finestra", c(None, false)), ("Chiudi la finestra del Finder.", c(Some("finder"), false)), ("Chiudi tutte le finestre del Terminale", c(Some("terminale"), true)),
            ("Chiudi il Finder", c(Some("finder"), true)), ("Chiudi la finestra del Finder e vedi le altre finestre", None), ("Chiudi la scheda", None), ("Chiudi la questione", None), ("Chiudi tutte le finestre", None),
        ] {
            assert_eq!(chiudi_finestre(detto), atteso, "{detto}");
        }
        assert!(stessa_app(if cfg!(windows) { "Windows Terminal" } else { "Terminal" }, "terminale") && stessa_app("Google Chrome", "chrome") && stessa_app("Terminale", "terminale") && stessa_app("Finder", "finder") && !stessa_app("Finder", "chrome"));
        assert!(["Chiuditi, Ultron!", "Chiuditi", "Ok, puoi andare", "Ultron, spegniti"].iter().all(|d| si_chiude(d)) && ["Chiudi la finestra", "Vai su Google", "Vai", "Puoi andare su YouTube"].iter().all(|d| !si_chiude(d)));
    }

    #[test]
    fn la_voce_si_cambia_parlando() {
        use QualeVoce::{Mia, Nome, Partenza, Prima, Senza, Tua};
        let nomi: Vec<String> = ["Stefano", "Enzo", "Marco", "Anna Rossi"].map(String::from).to_vec();
        let nome = |n: &str| Nome(n.to_owned());
        for (detto, quale) in [
            ("Usa la mia voce", Mia), ("Ultron, parla con la mia voce", Mia), ("Ok, passa alla mia voce.", Mia), ("Puoi usare la mia voce?", Mia), ("Switcha alla mia voce", Mia), ("Cambia voce, metti la mia", Mia), ("Parla come me", Mia), ("Voglio sentire la mia voce", Mia),
            ("Cambia voce e usa la mia", Mia), ("Adesso rispondimi con la mia voce, per favore", Mia),
            ("Torna alla tua voce", Tua), ("Rimetti la voce di default", Partenza), ("Torna alla voce normale", Partenza), ("Torna alla voce di default che avevamo prima", Partenza), ("Torna alla voce di sempre", Tua), ("Switcha alla tua voce", Tua), ("Cambia voce, torna alla tua", Tua), ("Torna alla tua voce di prima", Tua), ("Non usare più la mia voce", Tua), ("Basta con la mia voce", Tua), ("Usa la tua voce solita", Tua),
            ("Torna alla voce di prima", Prima), ("Cambia voce", Prima), ("Cambia la voce", Prima), ("Metti l'altra voce", Prima), ("Torna a parlare come prima", Prima), ("Torna alla voce precedente", Prima), ("Torna alla voce che avevamo prima", Prima), ("Cambia la tua voce", Prima), ("Non usare più la voce di Marco", Senza("Marco".into())), ("Usa la mia voce, grazie", Mia), ("Cambia voce, metti la mia, per favore", Mia), ("Cambia voce, metti Marco", nome("Marco")), ("Cambia voce, Enzo", nome("Enzo")), ("Cambia voce e torna a Enzo", nome("Enzo")), ("Non usare la mia voce, usa quella di Enzo", nome("Enzo")), ("Non usare la voce di Enzo, usa la mia", Mia), ("Non usare più la mia voce, grazie", Tua),
            ("Rispondimi con la voce di Marco", nome("Marco")),
            ("Usa la voce di Enzo", nome("Enzo")), ("Torna a Enzo", nome("Enzo")), ("Metti la voce Stefano", nome("Stefano")), ("Passa alla voce di Anna Rossi", nome("Anna Rossi")), ("Parla con la mia voce, quella di Marco", nome("Marco")), ("Usa la voce di Stefani", nome("Stefano")),
            ("Cambia voce da Enzo a Marco", nome("Marco")),
        ] {
            assert_eq!(cambia_voce(detto, &nomi), Some((quale, None)), "{detto}");
        }
        for (detto, quale, resto) in [
            ("Passa alla mia voce e dimmi che ore sono a Tokyo", Mia, "dimmi che ore sono a Tokyo"), ("Torna alla voce di Enzo, apri Chrome", nome("Enzo"), "apri Chrome"), ("Usa la mia voce e poi parla di calcio", Mia, "parla di calcio"),
            ("Usa la tua voce. Che tempo fa a Roma?", Tua, "Che tempo fa a Roma?"), ("Cambia voce e apri Chrome", Prima, "apri Chrome"), ("Usa la mia voce e rispondi a Marco", Mia, "rispondi a Marco"), ("Usa la mia voce e torna indietro", Mia, "torna indietro"), ("Cambia voce e rispondi a Marco", Prima, "rispondi a Marco"), ("Non usare più la mia voce e apri Chrome", Tua, "apri Chrome"), ("Usa la mia voce e rispondi alla mia mail", Mia, "rispondi alla mia mail"),
            ("Cambia voce, metti la mia e apri Chrome", Mia, "apri Chrome"), ("Usa la mia voce, grazie, e apri Chrome", Mia, "apri Chrome"),
        ] {
            assert_eq!(cambia_voce(detto, &nomi), Some((quale, Some(resto.to_owned()))), "{detto}");
        }
        for detto in [
            "Abbassa la voce", "Cambia la voce del video", "Registra la mia voce", "Usa la mia voce per leggere il testo", "Torna indietro", "Torna come prima", "Parla più piano", "Che voce hai?", "Passa a Marco", "Scrivi a Marco", "Rispondi a Marco", "Cambia scheda", "Metti la mia playlist",
            "Cambia", "Non cambiare voce", "Parla di Enzo", "Apri la pagina della voce di Enzo", "Usa la voce", "Rispondi al commento di Marco", "Torna alla pagina di prima", "Metti la voce più bassa", "Parla con Marco", "", "Ok",
            "Scegli la prima voce", "Usa la prima voce", "Passa alla voce precedente", "Torna da Marco", "Rispondi a Marco con la mia voce", "E", "Non", "Cambia e",
        ] {
            assert_eq!(cambia_voce(detto, &nomi), None, "{detto}");
        }
    }

    #[test]
    fn la_voce_e_i_commenti() {
        for (detto, quanto) in [("Abbassa la voce", Some(-30)), ("Mamma, può abbassare la voce?", Some(-30)), ("Parla più forte", Some(30)), ("Abbassa il volume", None), ("Che voce hai?", None),
            ("Abbassa un po' la voce", Some(-30)), ("Alza la voce per favore", Some(30)), ("Abbassa il tono della voce", Some(-30)), ("Ultron, parla più piano", Some(-30)),
            ("Riduci il tono formale della mail", None), ("Perché in questo video parla piano?", None), ("Alza la voce del video", None)] {
            assert_eq!(tono_di_voce(detto), quanto, "{detto}");
        }
        for (detto, quanti) in [("Ora vai sui commenti e leggimi i primi tre commenti.", Some(3)), ("Cosa dicono i commenti?", Some(5)), ("Leggimi il primo commento", Some(1)), ("Vai sui commenti", None), ("Rispondi al primo commento", None),
            ("Scrivi un commento che dice bravissimo", None), ("Lascia un commento e dimmi quando hai fatto", None)] {
            assert_eq!(leggi_commenti(detto), quanti, "{detto}");
        }
        for detto in ["Che impegni ho domani?", "Leggimi le ultime mail", "Ho mail nuove?", "Mi dici chi mi ha scritto oggi per mail?", "A che ora ho la call domani?", "Cosa ho in calendario lunedì?", "C'è posta?", "Quante mail non lette ho?",
            "Allora, senti, che impegni ho domani mattina?", "Ehm, mi dici che appuntamenti ho giovedì?", "Leggimi l'ultima mail di Marco", "Che mail ho ricevuto da questo cliente?", "Che riunioni ho oggi?", "Quando ho la prossima call?", "Con chi ho la call alle tre?", "Ho impegni stasera?", "Che impegni ho questa settimana?",
            "Senti, mi dici quante mail sono arrivate oggi?", "Che impegno lunedì mattina?", "Controlla la posta", "Ci sono novità nella posta?", "Cerca nella posta la fattura di Rossi", "Cerca le email di Marco", "Cerca gli impegni di domani", "Cerca l'appuntamento con Rossi", "Trova la mail di Marco"] {
            assert!(posta(detto), "{detto}");
        }
        for detto in ["Scrivi una mail a Marco", "Apri la posta", "Rispondi a questa mail", "Che cosa avevamo deciso nella call di lunedì?", "Di cosa parla questa mail?", "Posta questo video", "Apri il calendario", "Chi ha scritto la Divina Commedia?", "Aggiungi un impegno in calendario", "Com'è andata la call con Rossi?",
            "Scaricami la fattura che è arrivata per mail", "Stampa la mail che è arrivata oggi", "Prepara una mail per Marco che dice che sono in ritardo", "Avvisami quando ho una riunione oggi", "Leggimi la mail che ho aperta", "Leggimi la mail", "Riassumimi la mail che ho davanti", "Posta il reel che ho fatto",
            "Ho una call ora, abbassa la musica", "Che tempo fa domani? Ho un appuntamento a Milano", "Quando è nata la posta elettronica?", "Che cos'è la posta elettronica certificata?", "Quante mail si mandano al giorno nel mondo?", "Quando apre l'ufficio della posta?", "Cos'è l'agenda 2030?", "Guarda il calendario delle partite della Roma", "Leggimi l'agenda del Corriere", "Quali sono gli impegni di spesa del comune?",
            "Ho un impegno, ci sentiamo dopo", "Oggi ho tanti impegni e sono stanco", "Che mail ha mandato il cliente? Apri quella", "Trova la mail di Marco e prepara una risposta", "Annulla la riunione di domani, ora", "Disdici l'appuntamento che ho domani", "Controlla se è arrivata la mail di Rossi e rispondi che va bene",
            "Mostrami gli impegni che ho sullo schermo", "Dimmi un oggetto per una mail a un cliente", "Quando abbiamo fatto la call con Rossi Srl?", "Cerca su Google che cos'è l'agenda 2030"] {
            assert!(!posta(detto), "{detto}");
        }
        for (detto, atteso) in [
            ("Ricordati come si fa, chiamalo notizie del mattino", Some(("notizie del mattino", 1))), ("Ricordati queste ultime due cose come giro del mattino", Some(("giro del mattino", 2))),
            ("Salva quello che abbiamo fatto come report", Some(("report", 1))), ("Salvalo come il giro delle mail", Some(("giro delle mail", 1))), ("Ultron, impara le ultime tre cose e chiamale lunedì", Some(("lunedi", 3))),
            ("Ricordati come si fa", None), ("Ricordati che Marco è come un fratello", None), ("Salva il file come bozza", None), ("Salvalo come PDF", None), ("Salvalo come contratto finale", None), ("Salvami le ultime tre foto come sfondo", None), ("Ricorda che la procedura funziona come sempre", None), ("Ricordati la procedura per il rimborso, come da contratto", None), ("Imparalo come si deve", None),
            ("Impara questa procedura, chiamala rimborso spese", Some(("rimborso spese", 1))), ("Salva le ultime tre cose che abbiamo fatto come mattina", Some(("mattina", 3))), ("Salvalo come bozza", None), ("Salva questa cosa come promemoria", None), ("Ricordatelo, mia moglie si chiama Anna", None), ("Memorizza queste cose: latte, pane, chiama il medico", None),
            ("Vai su ansa.it e impara come si fa, chiamalo notizie", None), ("Ricordami come si fa la carbonara", None),
        ] {
            assert_eq!(da_imparare(detto), atteso.map(|(n, q)| (n.to_owned(), q)), "{detto}");
        }
        let nomi = ["notizie del mattino", "Giro del lunedì"];
        for (detto, atteso) in [("Rifammi le notizie del mattino", Some(nomi[0])), ("Notizie del mattino", Some(nomi[0])), ("Ok, fai il giro del lunedì adesso", Some(nomi[1])), ("Leggimi le notizie", None), ("Che giro è?", None)] {
            assert_eq!(da_rifare(detto, nomi.into_iter()), atteso, "{detto}");
        }
        for (detto, quante) in [("Ricordati queste due cose come giro del mattino", 2), ("Ricordati queste ultime due cose come giro del mattino", 2), ("Ok, salva le ultime tre cose come giro del mattino", 3)] {
            assert_eq!(da_imparare(detto), Some(("giro del mattino".into(), quante)), "{detto}");
        }
        assert_eq!(da_rifare("Fammi il giro del mattino", ["giro del mattino"].into_iter()), Some("giro del mattino"));
        assert!(solo_da_imparare("Ricordati come si fa, chiamalo notizie") && !solo_da_imparare("Vai su ansa.it e impara come si fa, chiamalo notizie"));
        assert!(di_calendario("Che impegni ho domani?") && !di_calendario("Leggimi le ultime mail"));
        assert!(["Ricordati come si fa", "Salvalo come giro del mattino", "D'ora in poi chiamami capo", "Dimentica il dentista", "Vai su ansa.it e impara come si fa"].iter().all(|d| parla_di_memoria(d))
            && ["Leggimi la pagina", "Che mail ho?", "Leggimi la mail di Salvatore", "Che cosa vuole Salvini?", "Perché Marco non risponde mai?", "Togli la musica", "Cancella la mail"].iter().all(|d| !parla_di_memoria(d)));
        assert_eq!(senza_regia("[pensieroso] Mmh, [mezza risata] ci sono."), "Mmh, ci sono.");
        assert!(sul_web("Cerca su internet Blender") && !sul_web("Cerca Rossi"));
        assert!(parla_del_cursore("Vedi il mio il mio cursore dove sono?") && parla_dello_schermo("Vedi il mio il mio cursore dove sono?"));
        assert_eq!(problema("Ambiguous: A different app is covering this control"), Some("Lì davanti c'è un'altra finestra.".into()));
    }

    #[test]
    fn la_conferma_si_chiede_in_italiano() {
        for (etichetta, attesa) in [("Invia", "Premo Invia?"), ("Type in Messaggio and press Enter", "Scrivo in Messaggio e mando?"), ("Shortcut save", "Procedo?"), ("", "Procedo?")] {
            assert_eq!(domanda(etichetta), attesa);
        }
    }

    #[test]
    fn la_pagina_della_ricerca_si_riconosce_da_sola() {
        for detto in ["Apri la pagina della ricerca", "Aprimi la pagina della ricerca.", "Ultron, mi apri la pagina della ricerca?", "Fammi vedere i risultati della ricerca", "Mostrami la ricerca", "Sì, apri la pagina della ricerca", "Apri la ricerca che hai fatto", "Ok, fammi vedere la pagina della ricerca, grazie"] {
            assert_eq!(apri_la_ricerca(detto, false).as_deref(), Some(""), "{detto}");
        }
        for detto in ["Sì", "Aprila", "Sì, aprila", "Apri la pagina", "Sì grazie", "Sì, fammela vedere"] {
            assert_eq!(apri_la_ricerca(detto, true).as_deref(), Some(""), "{detto}");
            assert_eq!(apri_la_ricerca(detto, false), None, "{detto}");
        }
        assert_eq!(apri_la_ricerca("Apri la ricerca sui chip", false).as_deref(), Some("sui chip"));
        for detto in ["Fammi una ricerca sulle novità AI", "A che punto è la ricerca?", "Apri la pagina di YouTube", "Apri le ricerche di Google", "Cerca la pagina della ricerca", "Apri la mail", "No", "Perfetto, grazie", "Vai su Gmail", "Apri YouTube"] {
            assert_eq!(apri_la_ricerca(detto, true), None, "{detto}");
        }
        assert!(stesso_argomento("sui chip", "Trova le novità sull'esportazione dei chip verso la Cina"));
        assert!(!stesso_argomento("su google", "Trova le novità sull'intelligenza artificiale"));
        assert_eq!(apri_la_ricerca("Apri la ricerca su Google", false), None);
        assert!(!stesso_argomento("sulle aziende agricole", "Trova le novità delle aziende di intelligenza artificiale"));
        assert!(!stesso_argomento("e leggimela", "Trova le novità sull'intelligenza artificiale"));
    }

    #[test]
    fn le_frasi_di_tutti_i_giorni_non_aspettano_un_modello() {
        for (detto, atteso) in [
            ("Apri YouTube.", "go to https://www.youtube.com/"),
            ("Aprimi YouTube", "go to https://www.youtube.com/"),
            ("Ultron, mi apri Chrome?", "open Google Chrome"),
            ("Apri Google Chrome", "open Google Chrome"),
            ("Vai su Gmail", "go to https://mail.google.com/"),
            ("Vai su repubblica.it", "go to https://repubblica.it"),
            #[cfg(target_os = "macos")]
            ("Apri le note", "open Notes"),
            #[cfg(target_os = "macos")]
            ("Apri il calendario", "open Calendar"),
            #[cfg(windows)]
            ("Apri il blocco note", "open Notepad"),
            #[cfg(windows)]
            ("Apri la calcolatrice", "open Calculator"),
            #[cfg(windows)]
            ("Apri esplora file", "open File Explorer"),
            ("Apri i download", "cartella Downloads"),
            ("Torna indietro", "go back"),
            ("Scorri in giù", "scroll down"),
            ("Vai in fondo", "scroll to the bottom"),
            ("Metti in pausa", "pause"),
            ("Metti il volume al 30 per cento", "volume 30"),
            ("Alza il volume", "volume up"),
            ("Attiva la modalità scura", "dark mode on"),
            ("Togli il tema scuro", "dark mode off"),
            ("Cerca ristoranti a Trastevere su Google", "go to https://www.google.com/search?q=ristoranti+a+trastevere"),
            ("Cerca il meteo di domani a Roma", "go to https://www.google.com/search?q=il+meteo+di+domani+a+roma"),
            ("Apri YouTube e cerca le ricette di Benedetta", "go to https://www.youtube.com/results?search_query=le+ricette+di+benedetta"),
            ("Apri Chrome e cerca voli per Milano", "go to https://www.google.com/search?q=voli+per+milano"),
            ("Apri Chrome e vai su YouTube", "go to https://www.youtube.com/"),
            ("Apri YouTube, cerca le ricette di Benedetta", "go to https://www.youtube.com/results?search_query=le+ricette+di+benedetta"),
            ("Metti Lucio Battisti su YouTube", "play lucio battisti on YouTube"),
            ("Apri YouTube e metti Lucio Battisti", "play lucio battisti on YouTube"),
            ("Clicca su Iscriviti", "Click iscriviti"),
        ] {
            assert_eq!(ordine(detto), atteso, "{detto}");
        }
    }

    #[test]
    fn il_resto_va_al_modello() {
        for detto in ["Scrivi una mail a Marco", "Cerca il file di ieri", "Che ore sono?", "Apri WhatsApp e scrivi a papà che arrivo", "Cerca la nota sul progetto", "", "Apri il sito della scuola di Chiara",
            "Vorrei sapere quanto costa"] {
            assert_eq!(subito(detto), None, "{detto}");
        }
    }

    #[test]
    fn si_e_no() {
        assert_eq!(risposta("Sì, procedi."), Some(true));
        assert_eq!(risposta("No, annulla."), Some(false));
        for no in ["Ok, aspetta", "Certo che no", "Non ancora", "No no, fermati"] {
            assert_eq!(risposta(no), Some(false), "{no}");
        }
        for altro in ["Apri YouTube", "Vai su Google", "Certo", "Sì"] {
            assert_ne!(risposta(altro), Some(false), "{altro}");
        }
        assert_eq!(risposta("Apri YouTube"), None);
        for si in ["Sì, sì, aprila, aprila, sì, apri.", "Va bene, mandalo.", "Sì, mandalo pure.", "Ok, vai, premi.", "Sì, in via.", "Certo, invia pure"] {
            assert_eq!(risposta(si), Some(true), "{si}");
        }
        for altro in ["Sì, apri YouTube", "Ok, scorri", "Sì, ma cambia il testo", "Vai via", "Dai", "", "Va bene così ma aspetta", "Premo invia"] {
            assert_ne!(risposta(altro), Some(true), "{altro}");
        }
        assert!(["In via", "Invia", "Vai", "Premo Invia", "Manda"].iter().all(|v| !si_deciso(v)) && ["Sì, invia", "Ok", "Va bene, mandalo", "Certo"].iter().all(|v| si_deciso(v)));
        assert!(riprende("Sì, continua pure.") && riprende("Continua") && !riprende("Continua a cercare voli"));
    }
}
