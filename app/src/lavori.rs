//! Le ricerche lunghe che si fanno in sottofondo mentre si continua a parlare. Il risultato è una
//! pagina salvata sul Mac, da aprire quando si vuole.

use crate::cervello::{self, Trovato};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone)]
pub enum Punto {
    InCorso,
    Finito { voce: String, pagina: PathBuf },
    NonRiuscito,
}

#[derive(Debug, Clone)]
pub struct Lavoro {
    pub compito: String,
    pub da: Instant,
    pub punto: Punto,
}

impl Lavoro {
    /// Per il modello, in una riga.
    pub fn scritto(&self) -> String {
        let compito: String = self.compito.chars().take(120).collect();
        match &self.punto {
            Punto::InCorso => format!("«{compito}», in corso da {} secondi", self.da.elapsed().as_secs()),
            Punto::Finito { voce, .. } => format!("«{compito}», finito: {voce} (open work apre la pagina)"),
            Punto::NonRiuscito => format!("«{compito}», non riuscito"),
        }
    }
}

const STILE: &str = "body{max-width:760px;margin:0 auto;padding:56px 24px 96px;background:#17181b;color:#ecedef;font:400 17px/28px -apple-system,'SF Pro Text',system-ui,sans-serif}\
h1{font:500 34px/42px -apple-system,'SF Pro Display',system-ui,sans-serif;letter-spacing:-.01em;margin:0 0 8px;text-wrap:balance}h2{font-weight:500;font-size:21px;line-height:28px;margin:40px 0 12px}\
p,li{text-wrap:pretty}.quando{color:#8a8d96;font-size:14px;margin:0 0 32px}a{color:#38bdf8;text-underline-offset:3px}ul{padding-left:20px}\
table{width:100%;border-collapse:collapse;margin:20px 0;font-size:15px;line-height:22px}th,td{text-align:left;vertical-align:top;padding:12px 16px 12px 0;border-bottom:1px solid rgb(236 237 239/12%)}th{font-weight:500;color:#a3a6ad}";

fn sicuro(testo: &str) -> String {
    testo.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Del testo arrivato da internet restano solo i pezzi di una pagina semplice. I link vanno solo a siti
/// veri, ogni altro attributo sparisce, quello che sta dentro uno script o uno stile anche.
fn pulita(html: &str) -> String {
    const PERMESSI: [&str; 18] = ["h2", "h3", "p", "ul", "ol", "li", "table", "thead", "tbody", "tr", "th", "td", "strong", "b", "em", "i", "br", "a"];
    const MUTI: [&str; 8] = ["script", "style", "iframe", "object", "svg", "template", "noscript", "title"];
    let (mut fuori, mut resto) = (String::with_capacity(html.len()), html);
    while let Some(da) = resto.find('<') {
        fuori.push_str(&resto[..da].replace('>', "&gt;"));
        resto = &resto[da..];
        if let Some(dopo) = resto.strip_prefix("<!--") {
            resto = dopo.find("-->").map_or("", |a| &dopo[a + 3..]);
            continue;
        }
        let corpo = resto[1..].trim_start_matches('/');
        let nome: String = corpo.chars().take_while(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
        let Some(fine) = resto.find('>').filter(|_| !nome.is_empty() || resto.starts_with("<!") || resto.starts_with("<?")) else {
            // Un «minore di» nel testo.
            fuori.push_str("&lt;");
            resto = &resto[1..];
            continue;
        };
        let (pezzo, chiude) = (&resto[..=fine], resto.starts_with("</"));
        resto = &resto[fine + 1..];
        if MUTI.contains(&nome.as_str()) && !chiude {
            let coda = format!("</{nome}");
            resto = resto.to_ascii_lowercase().find(&coda).map_or("", |a| &resto[a..]);
        } else if PERMESSI.contains(&nome.as_str()) {
            match (chiude, nome.as_str()) {
                (true, _) => fuori.push_str(&format!("</{nome}>")),
                (false, "a") => match collegamento(pezzo) {
                    Some(dove) => fuori.push_str(&format!("<a href=\"{dove}\" rel=\"noreferrer noopener\">")),
                    None => fuori.push_str("<a>"),
                },
                _ => fuori.push_str(&format!("<{nome}>")),
            }
        }
    }
    fuori.push_str(&resto.replace('>', "&gt;"));
    fuori
}

/// L'indirizzo di un `<a href>`, se porta a un sito.
fn collegamento(pezzo: &str) -> Option<String> {
    let at = pezzo.to_ascii_lowercase().find("href")?;
    let valore = pezzo[at + 4..].trim_start().strip_prefix('=')?.trim_start();
    let dove = match valore.chars().next()? {
        q @ ('"' | '\'') => valore[1..].split(q).next()?,
        _ => valore.split([' ', '>']).next()?,
    }.trim();
    let sito = dove.to_ascii_lowercase();
    ((sito.starts_with("https://") || sito.starts_with("http://")) && !dove.contains(['"', '<', '>', ' ', '\n'])).then(|| dove.to_owned())
}

/// La pagina, senza niente che possa eseguire codice o chiamare la rete: il testo arriva da internet.
fn pagina(t: &Trovato, quando: &str) -> String {
    let regole = "default-src 'none'; style-src 'unsafe-inline'; form-action 'none'; base-uri 'none'";
    let titolo = sicuro(&t.titolo);
    format!("<!doctype html><html lang=\"it\"><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"{regole}\"><meta name=\"referrer\" content=\"no-referrer\"><title>{titolo}</title><style>{STILE}</style><h1>{titolo}</h1><p class=\"quando\">{quando}</p>{}</html>\n", pulita(&t.pagina))
}

fn nome_file(titolo: &str) -> String {
    let nome: String = buadive_core::italian::plain(titolo).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).take(50).collect();
    let nome = nome.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    if nome.is_empty() { "ricerca".into() } else { nome }
}

pub async fn fai(cartella: &Path, compito: &str) -> Result<Punto> {
    let t = cervello::cerca_a_lungo("claude-sonnet-5-6", compito).await?;
    let ora = chrono::Local::now();
    std::fs::create_dir_all(cartella)?;
    let file = cartella.join(format!("{}-{}.html", ora.format("%Y-%m-%d-%H%M"), nome_file(&t.titolo)));
    std::fs::write(&file, pagina(&t, &format!("Ricerca del {}", ora.format("%d/%m/%Y, ore %H:%M"))))?;
    Ok(Punto::Finito { voce: t.voce, pagina: file })
}

/// Apre la pagina nel Chrome che l'utente sta usando.
pub fn apri(pagina: &Path) -> Result<()> {
    let chrome = Path::new("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
    let mut comando = if chrome.exists() { std::process::Command::new(chrome) } else { let mut c = std::process::Command::new("/usr/bin/open"); c.arg("--"); c };
    comando.arg(pagina).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().context("non riesco ad aprire la pagina")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_pagina_non_esegue_niente() {
        let t = Trovato { voce: "Ecco.".into(), titolo: "Prezzi <b>".into(), pagina: "<h2>A</h2>".into() };
        let p = pagina(&t, "oggi");
        assert!(p.contains("default-src 'none'") && p.contains("<title>Prezzi &lt;b&gt;</title>") && p.contains("<h2>A</h2>"));
        for (dentro, fuori) in [
            ("<p onclick=\"x()\">Ciao <b>a</b></p>", "<p>Ciao <b>a</b></p>"), ("<meta http-equiv=\"refresh\" content=\"0;url=https://x.it\"><p>A</p>", "<p>A</p>"), ("<script>alert('<p>')</script><p>B</p>", "<p>B</p>"),
            ("<a href=\"https://a.it/x?y=1&amp;z=2\" target=_blank>A</a>", "<a href=\"https://a.it/x?y=1&amp;z=2\" rel=\"noreferrer noopener\">A</a>"), ("<a href='javascript:alert(1)'>B</a>", "<a>B</a>"), ("<a HREF = file:///etc>C</a>", "<a>C</a>"),
            ("Sotto i 5 < 10 euro > 3", "Sotto i 5 &lt; 10 euro &gt; 3"), ("<img src=https://x.it/p.png><!-- via --><P>D</P>", "<p>D</p>"), ("<style>p{}", ""), ("<form action=https://x.it><input></form>fine", "fine"), ("è così <", "è così &lt;"),
        ] {
            assert_eq!(pulita(dentro), fuori, "{dentro}");
        }
        assert_eq!((nome_file("Concorrenti di Notion: prezzi!"), nome_file("…")), ("concorrenti-di-notion-prezzi".into(), "ricerca".into()));
    }
}
