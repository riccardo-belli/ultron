//! Quello che cambia fra Mac e Windows: cartelle, aperture, programmi da cercare e parole da dire. Il resto
//! dell'app non sa su che computer gira.

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

use std::path::{Path, PathBuf};

/// Una cartella dell'utente, con il nome inglese degli ordini: «Downloads», «Desktop», «Movies».
pub fn cartella(nome: &str) -> Option<PathBuf> {
    if nome.is_empty() { casa() } else { cartella_di_casa(nome) }
}

/// La cartella di Ultron, dove stanno gli avvii e `.env`: sopra al programma, o quella da cui è partito.
pub fn radice() -> PathBuf {
    let programma = std::env::current_exe().unwrap_or_default();
    programma.ancestors().skip(1).find(|c| c.join(format!("Avvia Ultron{AVVIO}")).is_file()).map(Path::to_owned).or_else(|| std::env::current_dir().ok()).unwrap_or_default()
}

/// Mette un file al posto di un altro in un colpo solo. Windows si rifiuta mentre qualcuno legge quello
/// vecchio, e allora si riprova per mezzo secondo.
pub fn scambia(nuovo: &Path, vecchio: &Path) -> std::io::Result<()> {
    for _ in 0..50 {
        match std::fs::rename(nuovo, vecchio) {
            Err(e) if cfg!(windows) && e.kind() == std::io::ErrorKind::PermissionDenied => std::thread::sleep(std::time::Duration::from_millis(10)),
            esito => return esito,
        }
    }
    std::fs::rename(nuovo, vecchio)
}

/// Il file lo legge solo l'utente. Su Windows è già così per tutta la cartella dei dati.
pub fn privato(come: &mut std::fs::OpenOptions) -> &mut std::fs::OpenOptions {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(come, 0o600);
    come
}

/// Le istruzioni e le frasi sono scritte per il Mac. Su Windows cambiano i nomi delle cose, i tasti e i
/// passi che lì non esistono: prima le frasi intere, poi le parole che restano.
#[cfg(any(windows, test))]
const SU_WINDOWS: &[(&str, &str)] = &[
    ("mai il doppio clic nel Finder. Di un .dmg ti dice che cosa contiene: se l'utente vuole usare il programma, subito dopo apri con open file l'app che c'è dentro.",
        "mai il doppio clic in Esplora file. Un .exe o un .msi scaricato fa partire l'installazione: se l'utente vuole il programma, aprilo con open file e poi segui la finestra che compare con Click sui suoi pulsanti."),
    ("o un'app dentro un disco appena aperto. Basta una parte", "o un programma dentro un disco appena aperto. Basta una parte"),
    ("- Quando macOS chiede il sì per aprire un'app scaricata, quella finestra la può premere solo l'utente: diglielo e fermati.",
        "- Quando Windows oscura lo schermo per chiedere se un programma può modificare il computer, o dice che ha protetto il PC, quella finestra la può premere solo l'utente: diglielo e fermati."),
    ("Se all'apertura compare la finestra per scegliere un file, o il foglio bianco non c'è ancora, creane uno nuovo con press keys cmd+n e POI: sì, mai con Annulla. Se l'app chiede la misura del foglio premi press keys enter. Se appena aperta chiede di spostarsi nelle Applicazioni, di controllare gli aggiornamenti o altro che non c'entra, scegli il pulsante che lascia tutto com'è, come \"Do Not Move\" o \"Don't Check\", metti POI: sì e vai avanti",
        "Paint si apre con il foglio bianco già pronto: per averne uno nuovo premi press keys ctrl+n e POI: sì, e se chiede di salvare quello di prima scegli \"Non salvare\", a meno che l'utente lo voglia tenere. Se appena aperta l'app chiede di accedere, di controllare gli aggiornamenti o altro che non c'entra, scegli il pulsante che lascia tutto com'è, come \"Non ora\", metti POI: sì e vai avanti"),
    ("c'è solo open <App name>: mai Spotlight.", "c'è solo open <App name>: mai il menu Start."),
    ("diventa testo sul Mac stesso", "diventa testo sul PC stesso"),
    ("l'assistente vocale dell'utente sul suo Mac.", "l'assistente vocale dell'utente sul suo PC con Windows."),
    ("Richiesta: Chiudi la finestra del Finder e dimmi che altro c'è aperto\nDI: Chiudo il Finder.\nFAI: close window \"Finder\"",
        "Richiesta: Chiudi la finestra di Esplora file e dimmi che altro c'è aperto\nDI: Chiudo Esplora file.\nFAI: close window \"File Explorer\""),
    ("in un altro spazio", "su un altro desktop"),
    ("nel Finder", "in Esplora file"), ("del Finder", "di Esplora file"), ("Il Finder", "Esplora file"), ("il Finder", "Esplora file"), ("Paintbrush", "Paint"), ("cmd+", "ctrl+"), ("macOS", "Windows"),
    ("sul Mac", "sul PC"), ("del Mac", "del PC"), ("suo Mac", "suo PC"),
];

#[cfg(any(windows, test))]
fn su_windows(testo: &str) -> String {
    SU_WINDOWS.iter().fold(testo.to_owned(), |t, (mac, windows)| if t.contains(mac) { t.replace(mac, windows) } else { t })
}

/// Un testo scritto per il Mac, con le parole di questo computer.
pub fn adatta(testo: &str) -> String {
    #[cfg(windows)]
    return su_windows(testo);
    #[cfg(not(windows))]
    testo.to_owned()
}

/// Dentro l'app le scorciatoie hanno un nome solo, «cmd»: su Windows il modello scrive «ctrl», che è lo stesso tasto.
pub fn ordine(scritto: &str) -> String {
    #[cfg(windows)]
    return tasti_di_windows(scritto);
    #[cfg(not(windows))]
    scritto.to_owned()
}

#[cfg(any(windows, test))]
fn tasti_di_windows(scritto: &str) -> String {
    let tasti = scritto.trim_start().get(..11).is_some_and(|c| c.eq_ignore_ascii_case("press keys "));
    if !tasti {
        return scritto.to_owned();
    }
    // Quello che sta fra virgolette è testo da scrivere.
    scritto.split('"').enumerate().map(|(i, pezzo)| if i % 2 == 1 { pezzo.to_owned() } else { ["control+", "Control+", "CTRL+", "Ctrl+", "ctrl+"].iter().fold(pezzo.to_owned(), |t, c| t.replace(c, "cmd+")) })
        .collect::<Vec<_>>().join("\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parole che in una frase per Windows non devono comparire.
    pub fn resta_del_mac(testo: &str) -> Option<&'static str> {
        ["Mac ", "Mac,", "Mac.", "macOS", "Finder", "Paintbrush", "cmd+", ".dmg", "Spotlight", "Do Not Move", "nelle Applicazioni"].into_iter().find(|p| testo.contains(p))
    }

    #[test]
    fn le_frasi_per_windows_non_parlano_del_mac() {
        for (mac, windows) in [
            ("Non trovo Pippo fra le app del Mac.", "Non trovo Pippo fra le app del PC."), ("Il Finder non ha aperto la cartella", "Esplora file non ha aperto la cartella"),
            ("prima press keys cmd+n e POI: sì", "prima press keys ctrl+n e POI: sì"), ("Blender è in un altro spazio e non viene davanti.", "Blender è su un altro desktop e non viene davanti."),
        ] {
            assert_eq!(su_windows(mac), windows);
        }
        for istruzioni in crate::cervello::istruzioni() {
            let testo = su_windows(&istruzioni);
            assert_eq!(resta_del_mac(&testo), None);
        }
        let tutto = crate::cervello::istruzioni().concat();
        for (mac, _) in SU_WINDOWS.iter().take(8) {
            assert!(tutto.contains(mac), "nelle istruzioni non c'è più: {mac}");
        }
    }

    #[test]
    fn ctrl_e_cmd_sono_lo_stesso_tasto() {
        for (scritto, letto) in [
            ("press keys ctrl+a", "press keys cmd+a"), ("press keys Ctrl+Shift+Z, \"ctrl+a\", enter", "press keys cmd+Shift+Z, \"ctrl+a\", enter"), ("press keys shift+a, \"cube\", enter", "press keys shift+a, \"cube\", enter"),
            ("Type \"ctrl+c\" in \"Note\"", "Type \"ctrl+c\" in \"Note\""), ("open Paint", "open Paint"),
        ] {
            assert_eq!(tasti_di_windows(scritto), letto);
        }
    }

    #[test]
    fn le_cartelle_hanno_un_posto() {
        assert_eq!(cartella(""), casa());
        for nome in ["Downloads", "Documents", "Desktop", "Pictures", "Movies", "Music"] {
            assert!(cartella(nome).is_some_and(|c| c.is_absolute()), "{nome}");
        }
    }
}
