//! Il Mac.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use tokio::process::Command;

/// Il programma che mostra le cartelle, come lo chiama il motore.
pub const ESPLORA: &str = "Finder";
/// L'estensione di un programma, dove la si cerca quando non è installato.
pub const PROGRAMMA: &str = ".app";
/// I programmi che stanno in un disco appena aperto.
pub const NEL_DISCO: &[&str] = &["app", "pkg"];
/// Un file che si apre come un disco.
pub const IMMAGINE: &str = "dmg";
/// Le finestre nuove vengono davanti da sole.
pub const VENGONO_DAVANTI: bool = true;
/// Com'è fatto un avvio nella cartella di Ultron.
pub const AVVIO: &str = ".command";
/// Dove si danno i permessi, nella barra.
pub const PERMESSI: &str = "Impostazioni di Sistema, Privacy e sicurezza";
pub const SCELTA_DEL_MICROFONO: &str = "Impostazioni, Suono";

/// Estensioni che eseguono qualcosa appena le si apre. Le app no: per quelle c'è già il controllo di macOS.
pub const ESEGUONO: &[&str] = &["command", "sh", "zsh", "bash", "tool", "terminal", "scpt", "scptd", "applescript", "workflow", "jar", "py", "rb", "pl", "mobileconfig"];

/// La cartella personale che tiene i dati dei programmi, e le sue parti da chiudere quando le note stanno
/// proprio lì: iCloud, Google Drive e Dropbox hanno le loro cartelle là dentro.
pub const DEI_PROGRAMMI: (&str, &[&str]) = ("Library", &["Accounts", "Application Support", "Caches", "Containers", "Cookies", "Group Containers", "Keychains", "Logs", "Mail", "Messages", "Preferences", "Safari"]);

/// Le variabili che servono a un programma lanciato con l'ambiente vuoto.
pub const AMBIENTE: &[&str] = &["HOME", "USER", "TMPDIR", "LANG"];

pub fn casa() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

pub fn cartella_di_casa(nome: &str) -> Option<PathBuf> {
    casa().map(|c| c.join(nome))
}

pub fn dati() -> PathBuf {
    casa().unwrap_or_default().join("Library/Application Support/Ultron")
}

/// Apre un file, una cartella o un'app con il programma che le spetta. Falso quando macOS non ci riesce.
pub async fn apri(cosa: &Path) -> Result<bool> {
    Ok(Command::new("/usr/bin/open").arg("--").arg(cosa).status().await?.success())
}

/// Apre un indirizzo o una pagina salvata nel Chrome che l'utente sta usando: «open» può finire in una copia invisibile.
pub fn apri_nel_browser(pagina: &std::ffi::OsStr) -> Result<()> {
    let chrome = Path::new("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
    let mut comando = if chrome.exists() { std::process::Command::new(chrome) } else { let mut c = std::process::Command::new("/usr/bin/open"); c.arg("--"); c };
    comando.arg(pagina).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().context("non riesco ad aprire la pagina")?;
    Ok(())
}

/// Un programma scaricato che si apre da solo, come un'app: qui macOS può fermarlo per chiedere all'utente.
pub fn e_una_app(file: &Path) -> bool {
    file.extension().is_some_and(|e| e == "app")
}

/// Un file che fa partire un'installazione, da seguire sullo schermo. Sul Mac le app si copiano e basta.
pub fn installa(_: &Path) -> bool {
    false
}

pub fn dischi() -> Vec<PathBuf> {
    // Il disco del Mac è un collegamento e non c'è.
    std::fs::read_dir("/Volumes").map(|v| v.flatten().map(|d| d.path()).filter(|d| !d.is_symlink()).collect()).unwrap_or_default()
}

/// Il giorno, con il lunedì a zero, e l'ora di adesso in un fuso orario.
pub async fn ora(fuso: &str) -> Option<(usize, String)> {
    let uscita = Command::new("/bin/date").env("TZ", fuso).env("LC_ALL", "C").arg("+%u %H:%M").output().await.ok()?;
    let testo = String::from_utf8(uscita.stdout).ok()?;
    let (giorno, ora) = testo.trim().split_once(' ')?;
    Some((giorno.parse::<usize>().ok()?.checked_sub(1)?, ora.to_owned()))
}

/// I nomi delle app installate, per correggere quello che il microfono sente male.
pub fn app_installate() -> Vec<String> {
    std::fs::read_dir("/Applications").into_iter().flatten().flatten().filter_map(|f| f.file_name().to_str()?.strip_suffix(".app").map(str::to_owned)).collect()
}

/// Node e il programma di Firecrawl, che è un file JavaScript.
pub fn firecrawl() -> Option<(PathBuf, PathBuf)> {
    let casa = casa()?;
    let strade: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    let trova = |nome: &str, altri: Vec<PathBuf>| strade.iter().map(|c| c.join(nome)).chain(altri).find(|f| f.is_file()).and_then(|f| f.canonicalize().ok());
    // Aperto dal Finder, Ultron non ha le cartelle del Terminale.
    let cli = trova("firecrawl", vec![casa.join(".npm-global/bin/firecrawl"), "/usr/local/bin/firecrawl".into(), "/opt/homebrew/bin/firecrawl".into()])?;
    let node = trova("node", vec![casa.join(".local/share/fnm/aliases/default/bin/node"), "/opt/homebrew/bin/node".into(), "/usr/local/bin/node".into()])?;
    Some((node, cli))
}

/// Un programma che lavora senza mostrare niente.
pub fn nascosto(comando: &mut Command) -> &mut Command {
    comando
}

/// Il comando scritto in un passo delle prove.
pub fn a_riga_di_comando(comando: &str) -> Command {
    let mut c = Command::new("/bin/zsh");
    c.args(["-c", comando]);
    c
}

/// Quali permessi mancano, di quelli che il motore non trova.
pub fn mancano(p: &reflexdesk::model::Permissions) -> Vec<&'static str> {
    [(p.accessibility, "Accessibilità"), (p.capture, "Registrazione schermo"), (p.microphone, "Microfono")].into_iter().filter(|(ok, _)| !ok).map(|(_, nome)| nome).collect()
}

/// Dove finisce quello che l'app scrive: qui ci pensa «Avvia Ultron.command».
pub fn uscita() {}

/// Con l'app già aperta un registro nuovo non si comincia: qui lo svuota «Avvia Ultron.command».
pub fn registro_da_capo() {}

/// Un avviso per quando non c'è ancora la barra.
pub fn avviso(testo: &str) {
    println!("{testo}");
}

/// Il nome vero di un'app installata, chiamata come la chiama l'utente.
pub fn installata(nome: &str) -> Option<String> {
    reflexdesk::navigation::installed_application(nome)
}

/// Un comando fra quelli che si aprono con un doppio clic nella cartella di Ultron.
pub fn avvio(nome: &str) -> std::process::Command {
    let mut c = std::process::Command::new("/bin/zsh");
    c.arg(super::radice().join(nome));
    c
}

/// Chi tiene aperto il file di Ultron ed è partito come programma vero: di solito uno solo.
fn accesi() -> Vec<String> {
    let scritto = |c: &mut std::process::Command| c.output().map(|u| String::from_utf8_lossy(&u.stdout).into_owned()).unwrap_or_default();
    let pid = scritto(std::process::Command::new("/usr/sbin/lsof").arg("-t").arg(dati().join("aperto")));
    pid.split_whitespace().filter(|p| scritto(std::process::Command::new("/bin/ps").args(["-o", "command=", "-p", p])).contains("target/release/ultron")).map(str::to_owned).collect()
}

pub fn acceso() -> bool {
    !accesi().is_empty()
}

/// Chiede a Ultron di chiudersi.
pub fn spegni() {
    for pid in accesi() {
        let _ = std::process::Command::new("/bin/kill").args(["-TERM", &pid]).status();
    }
}

/// Sul Mac basta il segnale di `spegni`.
pub fn quando_si_spegne(_: impl FnOnce() + Send + 'static) {}
