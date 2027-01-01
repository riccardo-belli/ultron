//! Firecrawl: cerca su internet e legge una pagina senza aprire niente sullo schermo. Passa dal suo
//! programma, che ha già l'accesso dell'utente: qui non passano chiavi.

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

/// Con questo argomento Ultron non apre la barra: offre le due ricerche a una sessione di Claude.
pub const SERVIZIO: &str = "--firecrawl";

struct Programma {
    node: PathBuf,
    cli: PathBuf,
}

static PROGRAMMA: LazyLock<Option<Programma>> = LazyLock::new(|| {
    let casa = PathBuf::from(std::env::var_os("HOME")?);
    let strade: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    let trova = |nome: &str, altri: Vec<PathBuf>| strade.iter().map(|c| c.join(nome)).chain(altri).find(|f| f.is_file()).and_then(|f| f.canonicalize().ok());
    // Aperto dal Finder, Ultron non ha le cartelle del Terminale.
    let cli = trova("firecrawl", vec![casa.join(".npm-global/bin/firecrawl"), "/usr/local/bin/firecrawl".into(), "/opt/homebrew/bin/firecrawl".into()])?;
    let node = trova("node", vec![casa.join(".local/share/fnm/aliases/default/bin/node"), "/opt/homebrew/bin/node".into(), "/usr/local/bin/node".into()])?;
    Some(Programma { node, cli })
});

pub fn c_e() -> bool {
    PROGRAMMA.is_some()
}

async fn lancia(argomenti: &[&str], entro: Duration) -> Result<String> {
    let p = PROGRAMMA.as_ref().context("Firecrawl non è installato")?;
    let mut comando = tokio::process::Command::new(&p.node);
    comando.arg(&p.cli).args(argomenti).env_clear().current_dir(std::env::temp_dir()).stdin(std::process::Stdio::null()).kill_on_drop(true);
    for nome in ["HOME", "USER", "TMPDIR", "LANG"] {
        if let Some(v) = std::env::var_os(nome) {
            comando.env(nome, v);
        }
    }
    comando.env("PATH", p.node.parent().unwrap_or(Path::new("/usr/bin"))).envs([("FIRECRAWL_NO_TELEMETRY", "1"), ("FIRECRAWL_NO_SEARCH_FEEDBACK", "1"), ("DO_NOT_TRACK", "1"), ("NO_COLOR", "1")]);
    let uscita = tokio::time::timeout(entro, comando.output()).await.context("Firecrawl took too long")??;
    let testo = String::from_utf8_lossy(&uscita.stdout).into_owned();
    if !uscita.status.success() || testo.trim().is_empty() {
        let motivo: String = String::from_utf8_lossy(&uscita.stderr).trim().chars().take(200).collect();
        bail!("Firecrawl non ha risposto: {motivo}");
    }
    Ok(testo)
}

/// I risultati uno sotto l'altro, con titolo, indirizzo e le parole trovate.
fn elenco(risposta: &str, quanti: usize) -> Result<String> {
    let v: Value = serde_json::from_str(risposta).context("Firecrawl ha risposto in un modo che non capisco")?;
    let trovati = v["data"]["web"].as_array().or_else(|| v["data"].as_array()).context("Firecrawl non ha dato risultati")?;
    let taglia = |v: &Value, quanto: usize| v.as_str().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(quanto).collect::<String>();
    let righe: Vec<String> = trovati.iter().take(quanti).enumerate()
        .map(|(i, r)| format!("{}. {}\n{}\n{}", i + 1, taglia(&r["title"], 160), taglia(&r["url"], 300), taglia(&r["description"], 500))).collect();
    ensure!(!righe.is_empty(), "Firecrawl non ha trovato niente");
    Ok(righe.join("\n\n"))
}

/// Cerca su internet. `quanti` va da uno a dieci.
pub async fn cerca(cosa: &str, quanti: usize) -> Result<String> {
    let cosa: String = cosa.trim().trim_start_matches('-').chars().take(300).collect();
    ensure!(!cosa.is_empty(), "manca che cosa cercare");
    let quanti = quanti.clamp(1, 10);
    elenco(&lancia(&["search", "--limit", &quanti.to_string(), "--country", "IT", "--json", "--", &cosa], Duration::from_secs(20)).await?, quanti)
}

/// Il testo di una pagina pubblica.
pub async fn leggi(indirizzo: &str) -> Result<String> {
    let indirizzo = pubblico(indirizzo).context("quell'indirizzo non si può leggere da fuori")?;
    let testo = lancia(&["scrape", "--only-main-content", "--format", "markdown", "--url", &indirizzo], Duration::from_secs(30)).await?;
    Ok(testo.trim().chars().take(24_000).collect())
}

/// Solo siti su internet: niente file, niente computer di casa, niente nomi e password nell'indirizzo.
pub fn pubblico(indirizzo: &str) -> Option<String> {
    let indirizzo = indirizzo.trim().trim_matches(['"', '«', '»', '<', '>']);
    if indirizzo.contains(|c: char| c.is_whitespace() || c == '\\') {
        return None;
    }
    let intero = if indirizzo.contains("://") { indirizzo.to_owned() } else { format!("https://{indirizzo}") };
    let u: tauri::Url = intero.parse().ok()?;
    let nome = u.host_str()?.to_lowercase();
    let vero = nome.contains('.') && nome.rsplit('.').next().is_some_and(|t| t.len() >= 2 && t.chars().all(|c| c.is_ascii_alphabetic()));
    let di_casa = [".local", ".localhost", ".internal", ".lan", ".home"].iter().any(|f| nome.ends_with(f));
    (["http", "https"].contains(&u.scheme()) && vero && !di_casa && u.username().is_empty() && u.password().is_none()).then_some(intero)
}

/// Le due ricerche come strumenti per la sessione che lavora in sottofondo, sul suo ingresso e la sua
/// uscita. Un messaggio per riga.
pub fn servizio() {
    let Ok(giro) = tokio::runtime::Runtime::new() else { return };
    let uscita = Arc::new(Mutex::new(std::io::stdout()));
    let scrivi = |uscita: &Mutex<std::io::Stdout>, v: Value| {
        if let Ok(mut u) = uscita.lock() {
            let _ = writeln!(u, "{v}");
            let _ = u.flush();
        }
    };
    for riga in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(v) = serde_json::from_str::<Value>(&riga) else { continue };
        let Some(id) = v.get("id").cloned() else { continue };
        let bene = |r: Value| json!({"jsonrpc": "2.0", "id": id, "result": r});
        match v["method"].as_str().unwrap_or_default() {
            "initialize" => scrivi(&uscita, bene(json!({"protocolVersion": v["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"), "capabilities": {"tools": {}}, "serverInfo": {"name": "firecrawl", "version": env!("CARGO_PKG_VERSION")}}))),
            "ping" => scrivi(&uscita, bene(json!({}))),
            "tools/list" => scrivi(&uscita, bene(strumenti())),
            "tools/call" => {
                let (nome, dati) = (v["params"]["name"].as_str().unwrap_or_default().to_owned(), v["params"]["arguments"].clone());
                let uscita = Arc::clone(&uscita);
                // Più ricerche insieme: ognuna risponde quando ha finito.
                giro.spawn(async move {
                    let esito = match nome.as_str() {
                        "cerca" => cerca(dati["cosa"].as_str().unwrap_or_default(), dati["quanti"].as_u64().unwrap_or(6) as usize).await,
                        "leggi" => leggi(dati["indirizzo"].as_str().unwrap_or_default()).await,
                        _ => Err(anyhow::anyhow!("strumento sconosciuto")),
                    };
                    let (testo, errore) = match esito { Ok(t) => (t, false), Err(e) => (format!("{e:#}"), true) };
                    scrivi(&uscita, json!({"jsonrpc": "2.0", "id": id, "result": {"content": [{"type": "text", "text": testo}], "isError": errore}}));
                });
            }
            _ => scrivi(&uscita, json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "non previsto"}})),
        }
    }
    giro.shutdown_timeout(Duration::from_secs(1));
}

fn strumenti() -> Value {
    let testo = |cosa: &str| json!({"type": "string", "description": cosa});
    json!({"tools": [
        {"name": "cerca", "description": "Cerca su internet con Firecrawl. Dà titolo, indirizzo e poche righe di ogni risultato.", "annotations": {"readOnlyHint": true},
         "inputSchema": {"type": "object", "properties": {"cosa": testo("Le parole da cercare"), "quanti": {"type": "integer", "minimum": 1, "maximum": 10}}, "required": ["cosa"]}},
        {"name": "leggi", "description": "Il testo intero di una pagina pubblica, con Firecrawl. Apre anche le pagine che caricano il testo con JavaScript.", "annotations": {"readOnlyHint": true},
         "inputSchema": {"type": "object", "properties": {"indirizzo": testo("L'indirizzo completo, con https")}, "required": ["indirizzo"]}}
    ]})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_pagine_di_internet() {
        for (dato, atteso) in [
            ("https://www.ansa.it/sito/notizie", Some("https://www.ansa.it/sito/notizie")), ("blender.org/download", Some("https://blender.org/download")),
            ("http://localhost:8080/x", None), ("http://192.168.1.1/", None), ("https://mac.local/x", None), ("file:///etc/passwd", None), ("https://a:b@sito.it/", None), ("--output=/tmp/x", None), ("https://sito.it/a b", None), ("", None),
        ] {
            assert_eq!(pubblico(dato).as_deref(), atteso, "{dato}");
        }
    }

    #[test]
    fn i_risultati_in_poche_righe() {
        let risposta = r#"{"success":true,"data":{"web":[{"url":"https://a.it","title":"A","description":"uno\n due"},{"url":"https://b.it","title":"B","description":""}]}}"#;
        assert_eq!(elenco(risposta, 1).unwrap(), "1. A\nhttps://a.it\nuno due");
        assert!(elenco(r#"{"success":true,"data":{"web":[]}}"#, 3).is_err() && elenco("no", 3).is_err());
        assert_eq!(strumenti()["tools"].as_array().map(Vec::len), Some(2));
    }
}
