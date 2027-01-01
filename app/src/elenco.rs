//! I titoli della pagina, contati dall'alto. «Il terzo video» è una questione di posizione: si
//! decide leggendo le coordinate, non chiedendo a un modello di contare.

use crate::italiano::{QualeCommento, somiglia_a_chi};
use buadive_core::italian::plain;
use reflexdesk::model::{Frame, Target};

const DURATA: &[&str] = &["ore", "ora", "minuti", "minuto", "secondi", "secondo", "hours", "hour", "minutes", "minute", "seconds", "second", "hours,", "hour,", "minutes,", "minute,"];
const PUBBLICITA: &[&str] = &["sponsorizzat", "sponsored", "annuncio", "promosso"];
/// Collegamenti che accompagnano un risultato senza esserlo.
const CONTORNO: &[&str] = &["vai al canale", "go to channel", "altre azioni", "action menu", "guarda piu tardi", "watch later"];
/// I canali nella colonna a sinistra di YouTube.
const CANALE: &[&str] = &["nuovi contenuti disponibili", "new content available", "in diretta ora"];
const RIGA: f64 = 60.0;

fn link(t: &Target) -> bool {
    matches!(t.role.as_str(), "AXLink" | "link") && t.rect.valid()
}

/// «Titolo 8 minuti e 49 secondi»: YouTube scrive così il collegamento a un video, a volte con il
/// canale dopo. «Carbonara in 20 Minuti: la ricetta» invece è un titolo.
fn e_un_video(nome: &str) -> bool {
    let parole: Vec<&str> = nome.split(' ').filter(|p| !p.is_empty()).collect();
    let durata = (1..parole.len()).rev().find(|i| DURATA.contains(&parole[*i]) && parole[i - 1].chars().all(|c| c.is_ascii_digit()));
    durata.is_some_and(|i| { let dopo = &parole[i + 1..]; dopo.len() <= 6 && dopo.first().is_none_or(|p| p.chars().next().is_some_and(char::is_alphanumeric)) })
}

/// Gli Shorts stanno in fila, stretti e senza durata: uno con «in 20 minuti» nel titolo resta uno Short.
fn fra_gli_shorts(t: &Target, tutti: &[&Target]) -> bool {
    t.rect.w < 260.0 && tutti.iter().filter(|a| (a.rect.y - t.rect.y).abs() < 14.0 && a.rect.w < 260.0 && (a.rect.x - t.rect.x).abs() > 40.0 && !e_un_video(&a.label)).count() >= 2
}

pub struct Titolo<'a> {
    pub controllo: &'a Target,
    pub pubblicita: bool,
}

pub fn titoli(schermo: &Frame) -> Vec<Titolo<'_>> {
    let mut link: Vec<&Target> = schermo.targets.iter().filter(|t| link(t) && t.label.split_whitespace().count() >= 3)
        .filter(|t| {
            let nome = plain(&t.label);
            !CONTORNO.iter().any(|c| nome.starts_with(c)) && !CANALE.iter().any(|c| nome.ends_with(c))
        }).collect();
    let tutti = link.clone();
    link.retain(|t| !(e_un_video(&t.label) && fra_gli_shorts(t, &tutti)));
    if link.iter().filter(|t| e_un_video(&t.label)).count() >= 2 {
        link.retain(|t| e_un_video(&t.label));
    } else {
        link.retain(|t| t.label.split_whitespace().count() >= 4);
    }
    link.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
    // Le schede di una griglia non sono allineate al pixel: prima le righe, poi da sinistra a destra.
    let mut righe: Vec<Vec<&Target>> = Vec::new();
    for t in link {
        match righe.last_mut().filter(|r| t.rect.y - r[0].rect.y < RIGA && r.iter().all(|a| (a.rect.x - t.rect.x).abs() > 40.0)) {
            Some(riga) => riga.push(t),
            None => righe.push(vec![t]),
        }
    }
    let mut visti = std::collections::HashSet::new();
    let mut titoli = Vec::new();
    for mut riga in righe {
        riga.sort_by(|a, b| a.rect.x.total_cmp(&b.rect.x));
        for t in riga {
            // La miniatura e il titolo portano allo stesso video con lo stesso nome.
            if visti.insert(plain(&t.label)) {
                let sotto = |x: f64, y: f64| y >= t.rect.y - 4.0 && y - t.rect.y < 150.0 && (x - t.rect.x).abs() < 260.0;
                let dice = |s: &str| PUBBLICITA.iter().any(|p| plain(s).starts_with(p));
                let pubblicita = schermo.spans.iter().any(|s| dice(&s.text) && sotto(s.rect.x, s.rect.y)) || schermo.targets.iter().any(|a| dice(&a.label) && sotto(a.rect.x, a.rect.y));
                titoli.push(Titolo { controllo: t, pubblicita });
            }
        }
    }
    titoli
}

/// I nomi dei video in vista, dall'alto, senza pubblicità.
pub fn video(schermo: &Frame) -> Vec<String> {
    titoli(schermo).into_iter().filter(|t| !t.pubblicita && e_un_video(&t.controllo.label)).map(|t| t.controllo.label.trim().to_owned()).collect()
}

/// L'elenco numerato da dare al modello, senza contare la pubblicità.
pub fn scritto(schermo: &Frame) -> String {
    let veri: Vec<String> = titoli(schermo).into_iter().filter(|t| !t.pubblicita).take(14).enumerate().map(|(i, t)| format!("{}. {}", i + 1, t.controllo.label.trim())).collect();
    if veri.is_empty() { String::new() } else { format!("\nTitoli contati dall'alto, senza pubblicità:\n{}", veri.join("\n")) }
}

/// Un commento di YouTube in vista.
pub struct Commento {
    pub autore: String,
    pub testo: String,
    /// Il suo «Rispondi». Manca quando il commento è lungo e il pulsante sta più sotto.
    pub rispondi: Option<Target>,
    /// Il suo «Mi piace», sulla stessa riga.
    pub mi_piace: Option<Target>,
}

const RISPONDI: &[&str] = &["rispondi", "reply"];
const ANNULLA: &[&str] = &["annulla", "cancel"];

fn si_chiama(t: &Target, nomi: &[&str]) -> bool {
    !t.editable && t.rect.valid() && nomi.contains(&t.label.trim().to_lowercase().as_str())
}

fn stessa_riga(a: &Target, b: &Target) -> bool {
    (a.rect.center().1 - b.rect.center().1).abs() < 24.0
}

/// «Mi piace», «Metti "Mi piace" a questo commento insieme ad altre 3 persone». Il pulsante accanto è
/// «Non mi piace».
pub fn e_mi_piace(nome: &str) -> bool {
    let nome = plain(nome);
    ["mi piace", "like"].contains(&nome.as_str()) || ["metti mi piace", "like this comment", "mi piace "].iter().any(|v| nome.starts_with(v))
}

fn mi_piace_accanto(schermo: &Frame, rispondi: &Target) -> Option<Target> {
    let vicino = |t: &&Target| !t.editable && !t.protected && t.rect.valid() && stessa_riga(t, rispondi) && e_mi_piace(&t.label);
    schermo.targets.iter().filter(vicino).min_by(|a, b| (a.rect.x - rispondi.rect.x).abs().total_cmp(&(b.rect.x - rispondi.rect.x).abs())).cloned()
}

/// La pagina Commenti di YouTube Studio: gli stessi pulsanti, disposti in un altro modo.
pub fn in_studio(schermo: &Frame) -> bool {
    schermo.window.title.contains("YouTube Studio")
}

/// Gli indirizzi dove Ultron sa leggere i commenti.
pub fn ha_commenti(indirizzo: &str) -> bool {
    indirizzo.contains("youtube.com/watch") || (indirizzo.contains("studio.youtube.com/") && indirizzo.contains("/comments"))
}

/// Quello chiesto fra i commenti in vista. Un nome preciso vince su uno che gli somiglia e su «il primo».
pub fn scegli_commento<'a>(commenti: &'a [Commento], quale: &QualeCommento, in_discorso: Option<&(String, String)>) -> Option<&'a Commento> {
    match quale {
        QualeCommento::Numero(n) => commenti.get(n.checked_sub(1)?),
        QualeCommento::Ultimo => commenti.last(),
        QualeCommento::Stesso => {
            let (autore, testo) = in_discorso?;
            commenti.iter().find(|c| c.autore == *autore && stesso_testo(&c.testo, testo))
        }
        QualeCommento::Nome(nome, numero) => {
            let detto = numero.and_then(|n| commenti.get(n.checked_sub(1)?));
            let uguali: Vec<&Commento> = commenti.iter().filter(|c| somiglia_a_chi(nome, &c.autore) == 2).collect();
            // «Il primo commento, quello di Davide»: se il primo è suo è quello, anche quando ne ha scritti altri.
            if let Some(c) = detto.filter(|d| uguali.is_empty() || uguali.iter().any(|c| std::ptr::eq(*c, *d))) {
                return Some(c);
            }
            let simili: Vec<&Commento> = commenti.iter().filter(|c| somiglia_a_chi(nome, &c.autore) == 1).collect();
            uguali.first().copied().or(if let [solo] = simili[..] { Some(solo) } else { None })
        }
    }
}

/// «23 ore fa», «1 day ago», «ieri»: la data di un commento.
fn e_una_data(testo: &str) -> bool {
    plain(testo).split(' ').any(|p| ["fa", "ago", "ieri", "yesterday", "adesso", "now"].contains(&p))
}

/// In Studio ogni riga finisce con il suo «Rispondi». Chi ha scritto è il «@nome» più in alto fra quello
/// e il «Rispondi» di prima: gli altri «@nome» sono citazioni.
fn commenti_di_studio(schermo: &Frame) -> Vec<Commento> {
    let annulla = |t: &Target| schermo.targets.iter().any(|n| si_chiama(n, ANNULLA) && stessa_riga(n, t));
    let mut righe: Vec<&Target> = schermo.targets.iter().filter(|t| si_chiama(t, RISPONDI) && !annulla(t)).collect();
    righe.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
    righe.dedup_by(|a, b| stessa_riga(a, b));
    // Nel riquadro aperto può esserci già scritto il nome a cui si risponde.
    let scrivo = |r: &reflexdesk::model::Rect| schermo.targets.iter().any(|t| t.editable && t.rect.valid() && t.rect.contains(r.center()));
    let scritte: Vec<(&str, reflexdesk::model::Rect)> = schermo.targets.iter().filter(|t| !t.editable && t.rect.valid()).map(|t| (t.label.trim(), t.rect))
        .chain(schermo.spans.iter().map(|s| (s.text.trim(), s.rect))).filter(|(_, r)| !scrivo(r)).collect();
    let mut nomi: Vec<(String, reflexdesk::model::Rect, bool)> = scritte.iter().filter(|(t, _)| t.starts_with('@')).filter_map(|(t, r)| {
        let (nome, resto) = t.split_once(char::is_whitespace).unwrap_or((t, ""));
        let accanto = || scritte.iter().any(|(d, q)| (q.center().1 - r.center().1).abs() < 12.0 && q.x > r.x && q.x < r.x + r.w + 220.0 && e_una_data(d));
        (nome.chars().count() > 1).then(|| (nome.to_owned(), *r, if resto.is_empty() { accanto() } else { e_una_data(resto) && resto.split_whitespace().count() <= 7 }))
    }).collect();
    if nomi.iter().any(|(.., data)| *data) {
        nomi.retain(|(.., data)| *data);
    }
    nomi.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
    (0..righe.len()).filter_map(|i| {
        let sopra = i.checked_sub(1).map_or(f64::MIN, |p| righe[p].rect.y);
        let (autore, dove, _) = nomi.iter().find(|(_, r, _)| r.y > sopra + 8.0 && r.y < righe[i].rect.y)?;
        let mut testo: Vec<_> = schermo.spans.iter().filter(|s| s.rect.y > dove.y + 10.0 && s.rect.y < righe[i].rect.y - 4.0 && (s.rect.x - dove.x).abs() < 40.0 && s.text.trim().chars().count() > 1).collect();
        testo.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
        let testo = testo.iter().map(|s| s.text.trim()).collect::<Vec<_>>().join(" ").chars().take(500).collect();
        // Di solito sta accanto a «Rispondi». Se la riga va a capo, resta dentro lo stesso commento.
        let sotto = righe[i].rect.y + 60.0;
        let fine = nomi.iter().map(|(_, r, _)| r.y).filter(|y| *y > righe[i].rect.y).fold(sotto, f64::min);
        let mi_piace = mi_piace_accanto(schermo, righe[i]).or_else(|| schermo.targets.iter().find(|t| !t.editable && !t.protected && t.rect.valid() && e_mi_piace(&t.label) && t.rect.y > dove.y && t.rect.y < fine).cloned());
        Some(Commento { autore: autore.clone(), testo, mi_piace, rispondi: Some(righe[i].clone()) })
    }).collect()
}

/// Chi ha scritto è «@nome» con la data accanto. Un «@nome» dentro al testo è una citazione.
pub fn commenti(schermo: &Frame) -> Vec<Commento> {
    if in_studio(schermo) {
        return commenti_di_studio(schermo);
    }
    let accanto = |t: &Target| schermo.targets.iter().any(|d| link(d) && !d.label.starts_with('@') && (d.rect.y - t.rect.y).abs() < 8.0 && d.rect.x >= t.rect.x + t.rect.w - 2.0 && d.rect.x < t.rect.x + t.rect.w + 60.0);
    let mut autori: Vec<&Target> = schermo.targets.iter().filter(|t| link(t) && t.label.starts_with('@') && !t.label.trim().contains(' ') && accanto(t)).collect();
    autori.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
    autori.dedup_by(|a, b| a.label == b.label && (a.rect.y - b.rect.y).abs() < 8.0);
    (0..autori.len()).map(|i| {
        let a = autori[i];
        let fine = autori.get(i + 1).map_or(f64::MAX, |d| d.rect.y - 2.0);
        let mut rispondi: Vec<&Target> = schermo.targets.iter()
            .filter(|t| si_chiama(t, RISPONDI) && t.rect.y > a.rect.y && t.rect.y < fine && !schermo.targets.iter().any(|n| si_chiama(n, ANNULLA) && stessa_riga(n, t))).collect();
        rispondi.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
        let rispondi = rispondi.first().map(|t| (*t).clone());
        let fine = rispondi.as_ref().map_or(fine, |t| t.rect.y);
        let mut righe: Vec<_> = schermo.spans.iter().filter(|s| s.rect.y > a.rect.y + 12.0 && s.rect.y < fine && (s.rect.x - a.rect.x).abs() < 40.0 && s.text.trim().chars().count() > 1).collect();
        righe.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
        let testo = righe.iter().map(|s| s.text.trim()).collect::<Vec<_>>().join(" ").chars().take(500).collect();
        Commento { autore: a.label.trim().to_owned(), testo, mi_piace: rispondi.as_ref().and_then(|t| mi_piace_accanto(schermo, t)), rispondi }
    }).collect()
}

/// Il riquadro aperto sotto quel «Rispondi», pronto per scrivere.
pub fn riquadro<'a>(schermo: &'a Frame, rispondi: &Target) -> Option<&'a Target> {
    if in_studio(schermo) {
        // Lì il campo può chiamarsi in un altro modo: è il primo sotto il pulsante, prima del commento dopo.
        let fine = commenti_di_studio(schermo).iter().filter_map(|c| c.rispondi.as_ref()).map(|t| t.rect.y).filter(|y| *y > rispondi.rect.y + 24.0).fold(f64::MAX, f64::min);
        return schermo.targets.iter().filter(|t| t.editable && !t.protected && t.rect.valid() && t.rect.y > rispondi.rect.y && t.rect.y < fine && t.rect.y - rispondi.rect.y < 220.0
            && !["cerca", "search", "filtr", "filter", "indirizz", "address"].iter().any(|p| plain(&t.label).contains(p))).min_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
    }
    schermo.targets.iter().find(|t| t.editable && t.rect.valid() && t.rect.y > rispondi.rect.y && t.rect.y - rispondi.rect.y < 90.0
        && ["aggiungi una risposta", "add a reply"].iter().any(|n| plain(&t.label).starts_with(n)))
}

/// Il commento «@nome number 2»: il secondo di quella persona fra quelli in vista.
pub fn quel_commento(schermo: &Frame, nome: &str) -> Option<Commento> {
    let (autore, quale) = nome.rsplit_once(" number ")?;
    commenti(schermo).into_iter().filter(|c| c.autore == autore).nth(quale.trim().parse::<usize>().ok()?.checked_sub(1)?)
}

/// Lo stesso commento riletto dopo uno scorrimento: la lettura dello schermo cambia qualche lettera, e in
/// fondo alla finestra se ne vede solo l'inizio.
pub fn stesso_testo(a: &str, b: &str) -> bool {
    let lettere = |t: &str| t.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<Vec<_>>();
    let (a, b) = (lettere(a), lettere(b));
    let (corto, lungo) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if corto.is_empty() || lungo.starts_with(&corto) {
        return !corto.is_empty();
    }
    if corto.len() < 12 {
        return false;
    }
    let lungo = &lungo[..lungo.len().min(corto.len() + corto.len() / 10)];
    let mut riga: Vec<usize> = (0..=lungo.len()).collect();
    for (i, c) in corto.iter().enumerate() {
        let mut angolo = riga[0];
        riga[0] = i + 1;
        for (j, l) in lungo.iter().enumerate() {
            let sopra = riga[j + 1];
            riga[j + 1] = (angolo + usize::from(c != l)).min(sopra + 1).min(riga[j] + 1);
            angolo = sopra;
        }
    }
    // Conta l'inizio del più lungo che gli somiglia di più: il resto può essere rimasto fuori dalla vista.
    riga.iter().min().is_some_and(|d| d * 5 <= corto.len())
}

/// Il nome da usare adesso per un commento già letto. Scorrendo i numeri cambiano, autore e parole no.
/// Vuoto quando non è in vista o quando ce ne sono due identici.
pub fn nome_di(schermo: &Frame, autore: &str, testo: &str) -> Option<String> {
    let suoi: Vec<Commento> = commenti(schermo).into_iter().filter(|c| c.autore == autore).collect();
    let dove = |simile: &dyn Fn(&str) -> bool| (0..suoi.len()).filter(|i| simile(&suoi[*i].testo)).collect::<Vec<_>>();
    let mut trovati = dove(&|t| t == testo);
    if trovati.is_empty() {
        // In fondo alla finestra un commento lungo si legge solo in parte.
        trovati = dove(&|t| stesso_testo(t, testo));
    }
    let [solo] = trovati[..] else { return None };
    Some(format!("{autore} number {}", solo + 1))
}

/// I commenti in vista con una risposta aperta sotto.
pub fn con_risposta(schermo: &Frame) -> Vec<String> {
    commenti(schermo).iter().filter_map(|c| nome_di(schermo, &c.autore, &c.testo)).filter(|n| manda_di(schermo, n).is_some()).collect()
}

/// Un ordine che serve a rispondere a un commento.
pub fn di_una_risposta(ordine: &str) -> bool {
    ordine.starts_with("Click \"Rispondi\" b") || (ordine.starts_with("Type \"") && ordine.contains("\" in \"reply to @"))
}

/// Con più risposte aperte, il riquadro e il pulsante sono quelli sotto il commento nominato.
pub fn riquadro_di<'a>(schermo: &'a Frame, nome: &str) -> Option<&'a Target> {
    riquadro(schermo, &quel_commento(schermo, nome)?.rispondi?)
}

pub fn manda_di<'a>(schermo: &'a Frame, nome: &str) -> Option<&'a Target> {
    let campo = riquadro_di(schermo, nome)?;
    let spazio = if in_studio(schermo) { 160.0 } else { 60.0 };
    let sotto = |t: &Target| t.rect.y > campo.rect.y && t.rect.y - (campo.rect.y + campo.rect.h) < spazio;
    schermo.targets.iter().find(|t| si_chiama(t, RISPONDI) && sotto(t) && schermo.targets.iter().any(|a| si_chiama(a, ANNULLA) && stessa_riga(a, t)))
}

/// Quante risposte sono aperte, pronte da mandare.
pub fn aperte(schermo: &Frame) -> usize {
    schermo.targets.iter().filter(|t| si_chiama(t, RISPONDI) && schermo.targets.iter().any(|a| si_chiama(a, ANNULLA) && stessa_riga(a, t))).count()
}

/// `Click "Rispondi" below "@nome number 1"` apre il riquadro, `Click "Rispondi" beside "Annulla" below
/// "@nome number 1"` manda: di pulsanti con quel nome la pagina è piena, vale solo quello descritto.
/// Vuoto quando l'ordine non è di questi.
pub fn rispondi_scelto<'a>(ordine: &str, schermo: &'a Frame) -> Option<Option<&'a Target>> {
    let resto = ordine.trim().strip_prefix("Click \"Rispondi\" ")?;
    if let Some(resto) = resto.strip_prefix("beside \"Annulla\"") {
        // Senza nome non si manda: quella sbagliata sarebbe peggio.
        return Some(resto.trim().strip_prefix("below \"").and_then(|r| r.strip_suffix('"')).and_then(|nome| manda_di(schermo, nome)));
    }
    let nome = resto.strip_prefix("below \"")?.strip_suffix('"')?;
    let trovato = quel_commento(schermo, nome).and_then(|c| c.rispondi);
    Some(trovato.and_then(|t| schermo.targets.iter().find(|a| a.id == t.id)))
}

/// `Click "Mi piace" below "@nome number 1"`: il «Mi piace» di quel commento. Vuoto quando l'ordine non è questo.
pub fn mi_piace_scelto<'a>(ordine: &str, schermo: &'a Frame) -> Option<Option<&'a Target>> {
    let nome = ordine.trim().strip_prefix("Click \"Mi piace\" below \"")?.strip_suffix('"')?;
    let trovato = quel_commento(schermo, nome).and_then(|c| c.mi_piace);
    Some(trovato.and_then(|t| schermo.targets.iter().find(|a| a.id == t.id)))
}

/// `Click "Modifica" number 2`: il secondo dall'alto fra i controlli che si chiamano tutti così.
pub fn numerato<'a>(ordine: &str, schermo: &'a Frame) -> Option<Option<&'a Target>> {
    let (nome, numero) = ordine.trim().strip_prefix("Click \"")?.rsplit_once("\" number ")?;
    let numero = numero.trim().parse::<usize>().ok().filter(|n| *n >= 1)?;
    let nome = plain(nome);
    let mut uguali: Vec<&Target> = schermo.targets.iter().filter(|t| !t.editable && !t.protected && t.rect.valid() && plain(&t.label) == nome).collect();
    uguali.sort_by(|a, b| if stessa_riga(a, b) { a.rect.x.total_cmp(&b.rect.x) } else { a.rect.y.total_cmp(&b.rect.y) });
    // L'icona dentro il suo pulsante non conta due volte.
    uguali.dedup_by(|a, b| a.rect.contains(b.rect.center()) || b.rect.contains(a.rect.center()));
    Some(uguali.get(numero - 1).copied())
}

/// Il pulsante del lettore: se il video sta andando e come si chiama. Vuoto quando non è in vista.
pub fn lettore(schermo: &Frame) -> Option<(bool, String)> {
    schermo.targets.iter().filter(|t| t.is_button_or_link()).find_map(|t| {
        // «Pausa (k)», e dopo il primo clic «Riproduci scorciatoia da tastiera k».
        let nome = plain(&t.label);
        let va = match nome.strip_suffix(" k")?.split(' ').next()? {
            "pausa" | "pause" => true,
            "riproduci" | "play" | "rivedi" | "replay" => false,
            _ => return None,
        };
        Some((va, t.label.trim().to_owned()))
    })
}

/// Quanti controlli ci sono nella pagina, tolte le schede e la barra del browser.
pub fn nella_pagina(schermo: &Frame) -> usize {
    let alto = schermo.window.bounds.y + 130.0;
    schermo.targets.iter().filter(|t| t.rect.y > alto).count()
}

/// Il nome fra virgolette di «Click "…"», anche quando dopo c'è quale: «Click "Modifica" number 2».
pub fn nome_del_clic(ordine: &str) -> Option<&str> {
    let resto = ordine.trim().strip_prefix("Click \"")?;
    let quale = ["\" number ", "\" below \"", "\" beside \""].iter().find_map(|v| resto.split_once(v)).map(|(nome, _)| nome);
    quale.or_else(|| resto.strip_suffix('"'))
}

/// Più azioni in un ordine solo. Quello che sta fra virgolette è un nome e non conta.
pub fn composto(ordine: &str) -> bool {
    let fuori: String = ordine.split('"').step_by(2).collect::<Vec<_>>().join(" ");
    fuori.contains(" and ") || fuori.contains(". ")
}

/// Un clic su un controllo nominato, con o senza virgolette.
pub fn e_un_clic(ordine: &str) -> bool {
    ordine.trim().get(..6).is_some_and(|v| v.eq_ignore_ascii_case("click ")) && !composto(ordine)
}

/// Il controllo citato dal modello c'è davvero. Un titolo lungo può essere stato accorciato.
pub fn esiste(schermo: &Frame, nome: &str) -> bool {
    let nome = plain(nome);
    let lungo = nome.split(' ').count() >= 3;
    schermo.targets.iter().map(|t| plain(&t.label)).filter(|l| !l.is_empty())
        .any(|l| l == nome || (lungo && (l.starts_with(&nome) || nome.starts_with(&l) && l.split(' ').count() >= 3)) || buadive_core::italian::likeness(&nome, &l) >= 0.85)
}

#[cfg(test)]
mod tests {
    use super::*;
    use reflexdesk::model::{Rect, Span};

    fn link(label: &str, x: f64, y: f64) -> Target {
        Target { role: "AXLink".into(), label: label.into(), rect: Rect { x, y, w: 300.0, h: 20.0 }, ..Target::default() }
    }

    #[test]
    fn un_commento_riletto_male_resta_lo_stesso() {
        let uno = "Haftalık alışveriş listesi hazırlamak için çok iyi";
        assert!(stesso_testo(uno, "Haftalik alisveriş listesi hazirlamak için cok iyi"));
        assert!(stesso_testo(uno, "Haftalik alisveris listesi"));
        assert!(stesso_testo("Bravissimo, la rifaccio domenica con il guanciale", "Bravissirno, la rifaccio domenica con il guanciale. Grazie anche per la dritta sul pecorino"));
        assert!(!stesso_testo("Grazie mille chef", "Grazie anche a te"));
        assert!(!stesso_testo("La carbonara con la panna no", "La carbonara con le uova intere viene male"));
        assert!(!stesso_testo("Top", "Tip"));
        assert!(!stesso_testo("", "Top"));
    }

    fn numeri(f: &Frame) -> String {
        scritto(f).lines().skip(2).map(|r| r.chars().take(8).collect::<String>()).collect::<Vec<_>>().join("|")
    }

    #[test]
    fn i_video_si_contano_dall_alto_senza_pubblicita_e_senza_doppioni() {
        let schermo = Frame {
            targets: vec![
                link("Terzo video 3 minuti e 2 secondi", 540.0, 780.0), link("Primo video 8 minuti e 49 secondi", 540.0, 380.0), link("Primo video 8 minuti e 49 secondi", 240.0, 375.0),
                link("Vai al canale Prove Tech 3 minuti", 540.0, 440.0), link("Suno Studio Music 1 minuto e 3 secondi", 540.0, 200.0), link("Secondo video 12 minuti", 540.0, 590.0),
                link("Informazioni su questi risultati di ricerca", 900.0, 160.0), link("Meramera. Nuovi contenuti disponibili.", 20.0, 300.0),
            ],
            spans: vec![Span { text: "Sponsorizzato".into(), rect: Rect { x: 560.0, y: 250.0, w: 80.0, h: 16.0 } }],
            ..Frame::default()
        };
        assert_eq!(numeri(&schermo), "1. Primo|2. Secon|3. Terzo");
    }

    #[test]
    fn in_una_griglia_si_va_da_sinistra_a_destra() {
        let schermo = Frame {
            targets: vec![link("Due video 4 minuti", 600.0, 402.0), link("Uno video 5 minuti", 200.0, 410.0), link("Quattro video 9 minuti", 600.0, 800.0), link("Tre video 7 minuti", 200.0, 803.0)],
            ..Frame::default()
        };
        assert_eq!(numeri(&schermo), "1. Uno v|2. Due v|3. Tre v|4. Quatt");
    }

    /// Le posizioni vere della pagina, con il riquadro aperto sotto il primo commento.
    fn pagina_dei_commenti(aperto: bool) -> Frame {
        let t = |id: &str, role: &str, label: &str, x: f64, y: f64, w: f64| Target { id: id.into(), role: role.into(), label: label.into(), rect: Rect { x, y, w, h: 21.0 }, editable: role.starts_with("AXText"), ..Target::default() };
        let mut targets = vec![
            t("cerca", "AXTextField", "Chiedi qualcosa", 1237.0, 531.0, 362.0), t("url", "AXTextField", "Barra degli indirizzi e di ricerca", 158.0, 640.0, 1247.0), t("yt", "AXTextField", "Cerca", 500.0, 690.0, 500.0), t("nuovo", "AXTextField", "", 52.0, 705.0, 156.0),
            t("a1", "AXLink", "@marco-b27", 68.0, 760.0, 103.0), t("d1", "AXLink", "2 settimane fa (modificato)", 175.0, 760.0, 146.0), t("cit", "AXLink", "@canale", 68.0, 784.0, 60.0), t("r1", "AXButton", "Rispondi", 183.0, 808.0, 74.0),
            t("a2", "AXLink", "@lettore64", 68.0, 960.0, 63.0), t("d2", "AXLink", "3 giorni fa", 134.0, 960.0, 54.0), t("r2", "AXButton", "Rispondi", 183.0, 1010.0, 74.0),
        ];
        if aperto {
            targets.extend([t("box", "AXTextArea", "Aggiungi una risposta…", 108.0, 842.0, 1113.0), t("no", "AXButton", "Annulla", 1047.0, 875.0, 80.0), t("si", "AXButton", "Rispondi", 1134.0, 875.0, 87.0)]);
        }
        let s = |text: &str, y: f64| Span { text: text.into(), rect: Rect { x: 68.0, y, w: 900.0, h: 17.0 } };
        Frame { targets, spans: vec![s("Mi spieghi meglio il secondo punto?", 784.0), s("Che bel video", 984.0)], ..Frame::default() }
    }

    #[test]
    fn ogni_commento_ha_il_suo_rispondi() {
        for aperto in [false, true] {
            let schermo = pagina_dei_commenti(aperto);
            let trovati: Vec<(String, String, Option<String>)> = commenti(&schermo).into_iter().map(|c| (c.autore, c.testo, c.rispondi.map(|t| t.id))).collect();
            assert_eq!(trovati, [("@marco-b27".into(), "Mi spieghi meglio il secondo punto?".into(), Some("r1".into())), ("@lettore64".into(), "Che bel video".into(), Some("r2".into()))], "aperto: {aperto}");
            let scelto = |o: &str| rispondi_scelto(o, &schermo).map(|t| t.map(|t| t.id.clone()));
            assert_eq!(scelto("Click \"Rispondi\" below \"@lettore64 number 1\""), Some(Some("r2".into())));
            assert_eq!(scelto("Click \"Rispondi\" below \"@nessuno number 1\""), Some(None));
            assert_eq!(scelto("Click \"Rispondi\" beside \"Annulla\" below \"@marco-b27 number 1\""), Some(aperto.then(|| "si".into())));
            assert_eq!(scelto("Click \"Rispondi\" beside \"Annulla\" below \"@lettore64 number 1\""), Some(None));
            assert_eq!(scelto("Click \"Rispondi\" beside \"Annulla\""), Some(None));
            assert_eq!(con_risposta(&schermo), if aperto { vec!["@marco-b27 number 1"] } else { vec![] });
            assert_eq!(scelto("Click \"Iscriviti\""), None);
            assert_eq!(riquadro(&schermo, schermo.find("r1").unwrap()).map(|t| t.id.as_str()), aperto.then_some("box"));
            assert!(riquadro(&schermo, schermo.find("r2").unwrap()).is_none());
            if aperto {
                // Con una seconda risposta aperta vale solo quella del commento nominato.
                let mut due = pagina_dei_commenti(true);
                let sotto = |id: &str, t: &Target| Target { id: id.into(), rect: Rect { y: t.rect.y + 202.0, ..t.rect }, ..t.clone() };
                let altri: Vec<Target> = [("box2", "box"), ("no2", "no"), ("si2", "si")].iter().map(|(n, v)| sotto(n, due.find(v).unwrap())).collect();
                due.targets.extend(altri);
                assert_eq!(aperte(&due), 2);
                assert_eq!(riquadro_di(&due, "@lettore64 number 1").unwrap().id, "box2");
                assert_eq!(manda_di(&due, "@lettore64 number 1").unwrap().id, "si2");
                assert_eq!(manda_di(&due, "@marco-b27 number 1").unwrap().id, "si");
                assert_eq!(con_risposta(&due).len(), 2);
                assert!(!reflexdesk::guard::opens_reply(&due, due.find("si2").unwrap()));
            }
            // Aprire il riquadro non chiede conferma, mandare sì.
            assert!(reflexdesk::guard::opens_reply(&schermo, schermo.find("r1").unwrap()));
            if aperto {
                assert!(!reflexdesk::guard::opens_reply(&schermo, schermo.find("si").unwrap()));
            }
        }
    }

    /// La pagina Commenti di Studio: nome e data insieme, tanti pulsanti uguali, il campo con un altro nome.
    fn pagina_di_studio(aperto: bool, insieme: bool) -> Frame {
        let t = |id: &str, role: &str, label: &str, x: f64, y: f64, w: f64| Target { id: id.into(), role: role.into(), label: label.into(), rect: Rect { x, y, w, h: 24.0 }, editable: role.starts_with("AXText"), ..Target::default() };
        let s = |text: &str, x: f64, y: f64| Span { text: text.into(), rect: Rect { x, y, w: 200.0, h: 17.0 } };
        let mut f = Frame::default();
        f.window.title = "Commenti del canale - YouTube Studio".into();
        f.targets = vec![t("cerca", "AXTextField", "Cerca in tutto il canale", 400.0, 90.0, 500.0), t("filtra", "AXTextField", "Filtra", 300.0, 200.0, 500.0)];
        for (i, (chi, testo)) in [("@davideprova12", "@canale ma i miei dati dove finiscono?"), ("@robo-7", "Bel video"), ("@annaverdi", "Grazie!")].iter().enumerate() {
            let y = 260.0 + 160.0 * i as f64 + if aperto && i > 0 { 150.0 } else { 0.0 };
            if insieme {
                f.spans.push(s(&format!("{chi} • 23 ore fa"), 360.0, y));
            } else {
                f.targets.push(t(&format!("a{i}"), "AXLink", chi, 360.0, y, 110.0));
                f.spans.push(s("23 ore fa", 480.0, y));
            }
            f.spans.extend([s(testo, 360.0, y + 24.0), s("Un titolo di video", 1100.0, y + 24.0)]);
            f.targets.extend([t(&format!("r{i}"), "AXButton", "Rispondi", 360.0, y + 60.0, 80.0), t(&format!("n{i}"), "AXButton", "0 risposte", 450.0, y + 60.0, 80.0), t(&format!("m{i}"), "AXCheckBox", "Mi piace", 560.0, y + 60.0, 24.0),
                t(&format!("x{i}"), "AXCheckBox", "Non mi piace", 600.0, y + 60.0, 24.0), t(&format!("c{i}"), "AXButton", "Cuore", 640.0, y + 60.0, 24.0)]);
        }
        if aperto {
            f.targets.extend([t("box", "AXTextArea", "", 400.0, 360.0, 600.0), t("no", "AXButton", "Annulla", 800.0, 430.0, 80.0), t("si", "AXButton", "Rispondi", 890.0, 430.0, 80.0)]);
            f.spans.push(s("@davideprova12 grazie", 405.0, 364.0));
        }
        f
    }

    #[test]
    fn in_studio_ogni_riga_ha_i_suoi_pulsanti() {
        for (aperto, insieme) in [(false, false), (false, true), (true, false), (true, true)] {
            let schermo = pagina_di_studio(aperto, insieme);
            let trovati = commenti(&schermo);
            let nomi: Vec<_> = trovati.iter().map(|c| (c.autore.as_str(), c.testo.as_str(), c.rispondi.as_ref().unwrap().id.as_str(), c.mi_piace.as_ref().unwrap().id.as_str())).collect();
            assert_eq!(nomi, [("@davideprova12", "@canale ma i miei dati dove finiscono?", "r0", "m0"), ("@robo-7", "Bel video", "r1", "m1"), ("@annaverdi", "Grazie!", "r2", "m2")], "{aperto} {insieme}");
            let premuto = |o: &str| mi_piace_scelto(o, &schermo).map(|t| t.map(|t| t.id.clone()));
            assert_eq!(premuto("Click \"Mi piace\" below \"@robo-7 number 1\""), Some(Some("m1".into())));
            assert_eq!((premuto("Click \"Mi piace\" below \"@nessuno number 1\""), premuto("Click \"Mi piace\"")), (Some(None), None));
            assert_eq!(numerato("Click \"Mi piace\" number 3", &schermo).unwrap().unwrap().id, "m2");
            assert!(numerato("Click \"Mi piace\" number 9", &schermo).unwrap().is_none() && numerato("Click \"Mi piace\"", &schermo).is_none());
            assert_eq!(riquadro_di(&schermo, "@davideprova12 number 1").map(|t| t.id.as_str()), aperto.then_some("box"));
            assert!(riquadro_di(&schermo, "@robo-7 number 1").is_none());
            assert_eq!(manda_di(&schermo, "@davideprova12 number 1").map(|t| t.id.as_str()), aperto.then_some("si"));
            assert_eq!(aperte(&schermo), usize::from(aperto));
            let scelto = |q: QualeCommento| scegli_commento(&trovati, &q, Some(&("@annaverdi".into(), "Grazie!".into()))).map(|c| c.autore.as_str());
            assert_eq!(scelto(QualeCommento::Numero(2)), Some("@robo-7"));
            assert_eq!(scelto(QualeCommento::Nome("Davide".into(), Some(1))), Some("@davideprova12"));
            assert_eq!(scelto(QualeCommento::Nome("Anna".into(), Some(1))), Some("@annaverdi"), "il nome vince sul numero");
            assert_eq!((scelto(QualeCommento::Nome("Luca".into(), None)), scelto(QualeCommento::Numero(7)), scelto(QualeCommento::Ultimo), scelto(QualeCommento::Stesso)), (None, None, Some("@annaverdi"), Some("@annaverdi")));
        }
        assert!(e_mi_piace("Metti \"Mi piace\" a questo commento insieme ad altre 3 persone") && !e_mi_piace("Metti \"Non mi piace\" a questo commento") && !e_mi_piace("Non mi piace"));
        assert!(ha_commenti("https://studio.youtube.com/channel/UC1/comments/inbox") && ha_commenti("https://www.youtube.com/watch?v=a") && !ha_commenti("https://studio.youtube.com/channel/UC1/videos") && !ha_commenti("https://www.youtube.com/"));
        assert_eq!(nome_del_clic("Click \"Mi piace\" number 2"), Some("Mi piace"));
        assert_eq!(nome_del_clic("Click \"Rispondi\" below \"@anna number 1\""), Some("Rispondi"));
    }

    /// Tre commenti della stessa persona: scorrendo il secondo diventa il primo, ma resta lui.
    #[test]
    fn un_commento_si_ritrova_dalle_parole() {
        let pagina = |testi: &[&str]| {
            let mut f = Frame::default();
            for (i, testo) in testi.iter().enumerate() {
                let y = 200.0 + 100.0 * i as f64;
                f.targets.extend([Target { rect: Rect { x: 68.0, y, w: 60.0, h: 20.0 }, ..link("@anna", 0.0, 0.0) }, Target { rect: Rect { x: 134.0, y, w: 60.0, h: 20.0 }, ..link("3 giorni fa", 0.0, 0.0) }]);
                f.targets.push(Target { id: format!("r{i}"), role: "AXButton".into(), label: "Rispondi".into(), rect: Rect { x: 183.0, y: y + 50.0, w: 74.0, h: 20.0 }, ..Target::default() });
                f.spans.push(Span { text: (*testo).into(), rect: Rect { x: 68.0, y: y + 24.0, w: 500.0, h: 16.0 } });
            }
            f
        };
        let tutti = pagina(&["Primo", "Secondo, più lungo", "Terzo"]);
        let nome = |f: &Frame, t: &str| nome_di(f, "@anna", t);
        assert_eq!(nome(&tutti, "Secondo, più lungo").as_deref(), Some("@anna number 2"));
        assert_eq!(nome(&pagina(&["Secondo, più lungo", "Terzo"]), "Secondo, più lungo").as_deref(), Some("@anna number 1"));
        assert_eq!(nome(&pagina(&["Terzo", "Secondo,"]), "Secondo, più lungo").as_deref(), Some("@anna number 2"));
        assert_eq!((nome(&pagina(&["Terzo"]), "Secondo, più lungo"), nome(&pagina(&["Grazie", "Grazie"]), "Grazie")), (None, None));
        assert!(di_una_risposta("Type \"ciao\" in \"reply to @anna number 1\"") && di_una_risposta("Click \"Rispondi\" beside \"Annulla\" below \"@anna number 1\"") && !di_una_risposta("Click \"Rispondi\""));
    }

    #[test]
    fn il_lettore_dice_se_il_video_va() {
        let con = |label: &str| Frame { targets: vec![link("Pausa caffè in ufficio", 0.0, 0.0), Target { role: "AXButton".into(), ..link(label, 24.0, 600.0) }], ..Frame::default() };
        assert_eq!(lettore(&con("Pausa (k)")), Some((true, "Pausa (k)".into())));
        assert_eq!(lettore(&con("Riproduci (k)")), Some((false, "Riproduci (k)".into())));
        assert_eq!(lettore(&con("Riproduci scorciatoia da tastiera k")).map(|l| l.0), Some(false));
        assert!(["Iscriviti", "Riproduzione automatica attiva", "Salva in una playlist"].iter().all(|l| lettore(&con(l)).is_none()));
    }

    #[test]
    fn un_nome_inventato_non_esiste() {
        let schermo = Frame { targets: vec![link("Voli low cost da Roma Fiumicino per Lisbona", 0.0, 0.0), link("Rome to Lisbon Flights", 0.0, 90.0)], ..Frame::default() };
        assert!(esiste(&schermo, "Rome to Lisbon Flights") && esiste(&schermo, "Voli low cost da Roma Fiumicino"));
        assert!(!esiste(&schermo, "Voli economici da Roma (ROME) a Lisbona (LIS) Skyscanner Italia"));
        assert_eq!(nome_del_clic("Click \"Rome to Lisbon Flights\""), Some("Rome to Lisbon Flights"));
        assert_eq!(nome_del_clic("Click biografia"), None);
        assert!(e_un_clic("Click biografia") && e_un_clic("Click \"Rome to Lisbon Flights\"") && !e_un_clic("Type \"a\" in \"b\""));
        assert!(e_un_clic("Click \"Salt and Pepper. Live\"") && composto("go to https://a.it and open the first video") && !composto("Type \"pane and vino\" in \"Cerca\""));
    }
}
