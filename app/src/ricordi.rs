//! Quello che resta da una volta all'altra: le cose che l'utente ha chiesto di ricordare e i compiti che
//! gli ha insegnato. Sta in un file solo, sul Mac, che si apre e si cancella a mano.

use anyhow::{Context, Result};
use buadive_core::italian::plain;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const FATTI: usize = 60;
const COMPITI: usize = 40;

/// Un compito imparato: la richiesta che lo aveva fatto partire e gli ordini che avevano funzionato.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Compito {
    pub nome: String,
    pub richiesta: String,
    pub passi: Vec<String>,
}

impl Compito {
    /// Per il modello che lo deve rifare.
    pub fn scritto(&self) -> String {
        format!(
            "Compito imparato «{}». L'utente l'aveva chiesto così: «{}». I passi che avevano funzionato, in ordine:\n{}\n\
            Rifallo adesso da capo con i dati di oggi, partendo dal primo passo: scrivi le righe come sono qui, e cambia solo quelle che la pagina di oggi non permette. L'hai già annunciato, quindi niente DI finché non hai il risultato. Alla fine di' in un colpo solo la risposta di ogni passo che ne aveva una, non solo dell'ultimo, senza nominare i passi.",
            self.nome, self.richiesta, self.passi.iter().map(|p| riga(p)).collect::<Vec<_>>().join("\n")
        )
    }
}

/// Aprire pagine, cartelle e app è uguale ogni volta: si rifà com'era, senza chiedere a nessuno. Leggere,
/// cliccare e scrivere dipendono da quello che c'è oggi sullo schermo e tornano al modello.
pub fn si_rifa_uguale(passo: &str) -> bool {
    let passo = passo.to_lowercase();
    ["go to https://", "open folder ", "search google for ", "volume "].iter().any(|c| passo.starts_with(c))
        || passo.starts_with("open ") && !["open file", "open work", "open video"].iter().any(|c| passo.starts_with(c)) && passo.split_whitespace().count() <= 4
}

/// Un passo com'è nel registro, scritto come lo scriverebbe il modello.
fn riga(passo: &str) -> String {
    for (capo, parola) in [("search ", "CERCA"), ("read http", "LEGGI"), ("ask mail ", "POSTA"), ("ask notes ", "NOTE")] {
        if let Some(resto) = passo.strip_prefix(capo) {
            return format!("{parola}: {}{resto}", if capo == "read http" { "http" } else { "" });
        }
    }
    if let Some(domanda) = passo.strip_prefix("answer ") {
        return format!("GUARDA: sì, e poi rispondi a «{domanda}»");
    }
    format!("FAI: {passo}")
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ricordi {
    fatti: Vec<String>,
    compiti: Vec<Compito>,
    #[serde(skip)]
    file: PathBuf,
}

/// Il ricordo di cui si parla.
#[derive(Debug, PartialEq)]
pub enum Quale {
    Questo(String),
    /// Somiglia, ma qualche parola non torna: prima di toglierlo si chiede.
    Forse(String),
    Tanti(Vec<String>),
    Nessuno,
}

/// Quante parole piene hanno in comune, sul totale di quelle cercate.
pub fn somiglia(cercato: &str, dove: &str) -> f32 {
    let piene = |t: &str| plain(t).split(' ').filter(|p| p.len() > 2 && !["che", "del", "della", "dei", "delle", "dal", "dalla", "nel", "nella", "alle", "mio", "mia", "miei", "per", "con", "una", "gli", "compito", "come", "cosa", "quella", "quello", "utente", "lutente", "dellutente"].contains(p))
        // «Prendo» e «prende», «mattina» e «mattino».
        .map(|p| p.chars().take(5).collect::<String>()).collect::<Vec<_>>();
    let (cercate, qui) = (piene(cercato), piene(dove));
    if cercate.is_empty() {
        return 0.0;
    }
    cercate.iter().filter(|p| qui.contains(p)).count() as f32 / cercate.len() as f32
}

/// Le sigle, i numeri e le parole corte che cambiano il senso: «Q1» e «Q2», «IG» e «FB».
fn sigle(t: &str) -> Vec<String> {
    const LEGAMI: &[&str] = &["il", "lo", "la", "le", "gli", "un", "uno", "una", "di", "da", "in", "con", "su", "per", "tra", "fra", "del", "dei", "dal", "dai", "nel", "nei", "sul", "sui", "al", "ai", "col", "ed", "od", "che", "chi", "non", "ho", "ha", "mi", "ti", "si", "ci", "vi", "ne", "mio", "mia", "tuo", "tua", "suo", "sua", "sono", "va", "fa", "ma", "se", "ora", "qui", "ok"];
    plain(t).split(' ').filter(|p| p.chars().count() > 1 && p.len() <= 3 && !LEGAMI.contains(p) || p.chars().any(|c| c.is_ascii_digit())).map(str::to_owned).collect()
}

/// La stessa parola, al più con l'ultima lettera diversa: «mattina» e «mattino», non «fatture» e «fatturato».
fn stessa_parola(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let uguali = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    a.len().abs_diff(b.len()) <= 1 && uguali + 1 >= a.len().max(b.len()) && (a == b || a.len().min(b.len()) > 3)
}

/// Le parole di `una` che in `altra` non ci sono e che cambiano il compito. «Di oggi» e «solito» no.
fn in_piu(una: &str, altra: &str) -> bool {
    const RIEMPIONO: &[&str] = &["compito", "oggi", "adesso", "subito", "favore", "grazie", "solito", "solita", "mio", "mia", "che", "del", "dei", "della", "delle", "nel", "nella", "alla", "alle", "agli", "per", "con", "una", "gli", "dal", "dalla", "stamattina", "nuovo", "fammi", "come", "cosa", "quella", "quello", "ricordo", "memoria", "utente", "lutente"];
    let altra = plain(altra);
    plain(una).split(' ').filter(|p| p.len() > 2 && !RIEMPIONO.contains(p)).any(|p| !altra.split(' ').any(|q| stessa_parola(p, q)))
}

impl Ricordi {
    pub fn apri(file: &Path) -> Self {
        let mut letti: Self = std::fs::read(file).ok().and_then(|b| match serde_json::from_slice(&b) {
            Ok(r) => Some(r),
            Err(e) => {
                // Un file scritto male a mano non si perde: si mette da parte.
                tracing::warn!("I ricordi non si leggono: {e}");
                let _ = std::fs::rename(file, file.with_extension("rotto.json"));
                None
            }
        }).unwrap_or_default();
        letti.file = file.to_owned();
        letti
    }

    /// Prima un file accanto, poi al posto di quello vecchio: un'interruzione a metà non perde niente.
    fn salva(&self) -> Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let nuovo = self.file.with_extension("nuovo");
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&nuovo).context("i ricordi non si salvano")?;
        std::io::Write::write_all(&mut f, &serde_json::to_vec_pretty(self)?)?;
        f.sync_all()?;
        Ok(std::fs::rename(&nuovo, &self.file)?)
    }

    pub fn ricorda(&mut self, fatto: &str) -> Result<()> {
        let fatto: String = fatto.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
        self.fatti.retain(|f| plain(f) != plain(&fatto));
        self.fatti.push(fatto);
        if self.fatti.len() > FATTI {
            self.fatti.remove(0);
        }
        self.salva()
    }

    /// Quale ricordo o compito vuol dire l'utente. Non toglie niente.
    pub fn quale(&self, cosa: &str) -> Quale {
        let tutti = || self.fatti.iter().map(|f| (f, false)).chain(self.compiti.iter().map(|c| (&c.nome, true)));
        let detto = plain(cosa);
        if let Some((uguale, _)) = tutti().find(|(t, _)| plain(t) == detto) {
            return Quale::Questo(uguale.clone());
        }
        // Di un compito si dice il nome, a volte con altre parole intorno.
        // «Report Q1» non è «report Q2»: una sigla o un numero che non torna esclude il ricordo.
        let voti: Vec<(&String, f32)> = tutti().filter(|(t, _)| { let sue = sigle(t); sigle(cosa).iter().all(|p| sue.contains(p)) }).map(|(t, compito)| (t, somiglia(cosa, t).max(if compito && !in_piu(cosa, t) { somiglia(t, cosa) } else { 0.0 }))).collect();
        let meglio = voti.iter().map(|(_, v)| *v).fold(0.0, f32::max);
        if meglio < 0.5 {
            return Quale::Nessuno;
        }
        let vicini: Vec<String> = voti.iter().filter(|(_, v)| *v > meglio - 0.01).map(|(t, _)| (*t).clone()).collect();
        match vicini.as_slice() {
            // «Il controllo di Rossi» non è «il contratto con Rossi»: tutte le parole dette devono esserci.
            [uno] if meglio > 0.99 && !in_piu(cosa, uno) => Quale::Questo(uno.clone()),
            [uno] => Quale::Forse(uno.clone()),
            _ => Quale::Tanti(vicini),
        }
    }

    pub fn togli(&mut self, ricordo: &str) -> Result<()> {
        self.fatti.retain(|f| f != ricordo);
        self.compiti.retain(|c| c.nome != ricordo);
        self.salva()
    }

    pub fn impara(&mut self, compito: Compito) -> Result<()> {
        self.compiti.retain(|c| plain(&c.nome) != plain(&compito.nome));
        self.compiti.push(compito);
        if self.compiti.len() > COMPITI {
            self.compiti.remove(0);
        }
        self.salva()
    }

    /// Il compito con quel nome, o l'unico che contiene tutte le parole dette. Uno che somiglia soltanto no:
    /// «mail ai fornitori» non è «mail ai clienti».
    pub fn compito(&self, nome: &str) -> Option<&Compito> {
        self.compiti.iter().find(|c| plain(&c.nome) == plain(nome)).or_else(|| {
            let vale = |c: &&Compito| {
                let (dette, sue) = (sigle(nome), sigle(&c.nome));
                if dette.iter().any(|p| !sue.contains(p)) || sue.iter().any(|p| !dette.contains(p)) {
                    return false;
                }
                // Il nome detto a metà, o tutto con intorno parole che non lo cambiano.
                somiglia(nome, &c.nome) > 0.99 && !in_piu(nome, &c.nome) || somiglia(&c.nome, nome) > 0.99 && !in_piu(&c.nome, nome) && !in_piu(nome, &c.nome)
            };
            let mut simili = self.compiti.iter().filter(vale);
            simili.next().filter(|_| simili.next().is_none())
        })
    }

    pub fn fatti(&self) -> &[String] {
        &self.fatti
    }

    pub fn nomi(&self) -> impl Iterator<Item = &str> {
        self.compiti.iter().map(|c| c.nome.as_str())
    }

    /// Per il modello, a ogni richiesta. Vuoto quando non c'è niente.
    pub fn scritto(&self) -> String {
        let mut c = String::new();
        if !self.fatti.is_empty() {
            c += &format!(" L'utente ti ha chiesto di ricordare: {}.", self.fatti.join("; "));
        }
        if !self.compiti.is_empty() {
            c += &format!(" Compiti imparati: {}.", self.compiti.iter().map(|k| format!("«{}»", k.nome)).collect::<Vec<_>>().join(", "));
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn si_rifanno_da_soli_solo_i_passi_sempre_uguali() {
        for si in ["go to https://www.gazzetta.it", "open Paintbrush", "open folder Downloads", "Open Google Chrome", "search google for meteo milano"] {
            assert!(si_rifa_uguale(si), "{si}");
        }
        for no in ["answer Che tempo fa?", "Click \"Accetta\"", "open file \"latest\"", "open work", "Open WhatsApp, open the chat \"Marco\" and type \"ciao\"", "Type \"x\" in \"Cerca\" and press Enter", "ask mail oggi", "build in Blender: una casa"] {
            assert!(!si_rifa_uguale(no), "{no}");
        }
    }

    #[test]
    fn i_ricordi_restano() {
        let file = std::env::temp_dir().join(format!("ultron-ricordi-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut r = Ricordi::apri(&file);
        assert_eq!(r.scritto(), "");
        r.ricorda("Il dentista si chiama Paolo Verdi").unwrap();
        r.ricorda("il dentista si chiama paolo verdi.").unwrap();
        r.ricorda("Preferisce i voli del mattino").unwrap();
        r.impara(Compito { nome: "Notizie del mattino".into(), richiesta: "Apri l'Ansa e leggimi i titoli".into(), passi: vec!["go to https://www.ansa.it".into(), "read https://www.ansa.it".into(), "ask mail Che impegni ho oggi?".into(), "read comments 3".into()] }).unwrap();
        let mut r = Ricordi::apri(&file);
        assert_eq!((r.fatti.len(), r.compiti.len()), (2, 1));
        assert!(r.compito("notizie del mattino").is_some() && r.compito("le notizie").is_some() && r.compito("la spesa").is_none());
        assert!(r.compito("Notizie del mattino").unwrap().scritto().contains("\nFAI: go to https://www.ansa.it\nLEGGI: https://www.ansa.it\nPOSTA: Che impegni ho oggi?\nFAI: read comments 3\n"));
        assert_eq!(r.quale("il dentista"), Quale::Questo("il dentista si chiama paolo verdi.".into()));
        r.togli("il dentista si chiama paolo verdi.").unwrap();
        assert_eq!(r.quale("il compito notizie del mattino"), Quale::Questo("Notizie del mattino".into()));
        r.togli("Notizie del mattino").unwrap();
        assert_eq!(r.quale("la patente"), Quale::Nessuno);
        assert_eq!(Ricordi::apri(&file).scritto(), " L'utente ti ha chiesto di ricordare: Preferisce i voli del mattino.");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn nel_dubbio_non_si_toglie_e_non_si_rifa() {
        let compito = |nome: &str| Compito { nome: nome.into(), richiesta: "x".into(), passi: vec!["wait 1".into()] };
        let fatti = ["Marco Rossi è il commercialista", "Il compleanno di Marco è il 3 maggio", "Marco è allergico alle noci", "L'utente prende i voli solo di mattina", "Il codice del cancello dell'ufficio è 9876"];
        let r = Ricordi { fatti: fatti.map(String::from).to_vec(), compiti: ["giro del mattino", "mail ai clienti", "report vendite", "report acquisti"].map(compito).to_vec(), file: PathBuf::new() };
        for cosa in ["Il telefono di Marco Rossi", "Il codice del cancello di casa"] {
            assert!(matches!(r.quale(cosa), Quale::Forse(_)), "{cosa}: {:?}", r.quale(cosa));
        }
        assert!(matches!(r.quale("Marco"), Quale::Tanti(v) if v.len() == 3));
        assert!(matches!(r.quale("il compito report"), Quale::Tanti(v) if v.len() == 2));
        assert_eq!(r.quale("la cosa dei voli"), Quale::Questo(fatti[3].into()));
        assert_eq!(r.quale("tutto"), Quale::Nessuno);
        for (nome, atteso) in [("giro del pomeriggio", None), ("mail ai fornitori", None), ("report", None), ("mail di Marco", None), ("la spesa", None), ("il giro", Some("giro del mattino")), ("giro della mattina", Some("giro del mattino")), ("report vendite di oggi", Some("report vendite"))] {
            assert_eq!(r.compito(nome).map(|c| c.nome.as_str()), atteso, "{nome}");
        }
        assert!(somiglia("L'utente prende i voli solo di mattina", "Ricordati che i voli li prendo solo di mattina") > 0.9 && somiglia("Il bonifico va su un altro conto", "Leggimi la mail di Salvatore") < 0.3);
    }

    #[test]
    fn una_sigla_diversa_e_un_altra_cosa() {
        let compito = |nome: &str| Compito { nome: nome.into(), richiesta: "x".into(), passi: vec!["wait 1".into()] };
        let r = Ricordi { fatti: vec!["Il report Q1 va a Anna".into()], compiti: ["post su IG", "mail", "report fatture"].map(compito).to_vec(), file: PathBuf::new() };
        for (nome, atteso) in [("post su FB", None), ("post su IG", Some("post su IG")), ("il post su IG di oggi", Some("post su IG")), ("mail ai fornitori", None), ("la mail", Some("mail")), ("report fatturato", None), ("report delle fatture", Some("report fatture"))] {
            assert_eq!(r.compito(nome).map(|c| c.nome.as_str()), atteso, "{nome}");
        }
        assert_eq!(r.quale("il report Q2"), Quale::Nessuno);
        let r2 = Ricordi { fatti: vec!["Il contratto con Rossi scade a marzo".into()], compiti: vec![compito("mail")], file: PathBuf::new() };
        assert!(!matches!(r2.quale("il controllo di Rossi"), Quale::Questo(_)) && !matches!(r2.quale("la mail di Marco sul dentista"), Quale::Questo(_)));
        assert!(matches!(r.quale("il report Q1"), Quale::Questo(_)));
    }
}
