//! Gemini Decision 2, il modello con cui Google sceglie fra risposte già scritte: quale controllo
//! premere, se il clic di prima è riuscito. Dove il nome del pulsante basta non serve nessun modello.
//! Quando la chiave non ha credito o Google non risponde, sceglie Claude come prima.

use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use reflexdesk::decision;
use reflexdesk::engine::Runtime;
use reflexdesk::model::{Frame, Step};
use serde_json::Value;
use tokio::sync::Notify;

/// Ogni quanto si riprova finché non risponde.
const PAUSA: Duration = Duration::from_secs(120);

/// La chiave arriva dall'avvio e resta solo in memoria.
pub static CHIAVE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Per il centro di controllo: «acceso», «credito», «chiave», «prova» mentre si chiede, oppure «no».
static STATO: std::sync::RwLock<&'static str> = std::sync::RwLock::new("prova");

pub fn stato() -> &'static str {
    STATO.read().map_or("no", |s| *s)
}

fn e_adesso(quale: &'static str) {
    if let Ok(mut s) = STATO.write() {
        *s = quale;
    }
}

/// La domanda più piccola che Google accetta nella stessa forma di quelle vere.
fn saggio() -> Result<Value> {
    decision::build(&Frame::default(), &Step::new("Observe only."), None)
}

/// Una chiave appena incollata, provata con una domanda vera: «credito» o «chiave» quando è quello che manca.
pub async fn prova(rete: &reqwest::Client, chiave: &str) -> std::result::Result<(), &'static str> {
    let domanda = saggio().map_err(|_| "no")?;
    decision::send(rete, &reflexdesk::settings::Keys::google_only(chiave), "check", domanda).await.map(|_| ()).map_err(|e| perche(&e.to_string()))
}

fn perche(motivo: &str) -> &'static str {
    if motivo.contains("no credit") { "credito" } else if motivo.contains("API key") { "chiave" } else if motivo.contains("rate limited") { "piena" } else { "no" }
}

/// Accende Decision 2 quando risponde e lo spegne quando `caduta` dice che ha smesso.
pub async fn sorveglia<F: Future<Output = Result<()>>>(prova: impl Fn() -> F, accendi: impl Fn(bool), caduta: Arc<Notify>, pausa: Duration) {
    let mut detto = String::new();
    loop {
        let da = Instant::now();
        match prova().await {
            Ok(()) => {
                // Un avviso arrivato mentre era spento non vale per adesso.
                let _ = tokio::time::timeout(Duration::ZERO, caduta.notified()).await;
                accendi(true);
                e_adesso("acceso");
                detto.clear();
                tracing::info!("Decision 2 acceso: ha risposto in {} ms", da.elapsed().as_millis());
                caduta.notified().await;
                accendi(false);
                e_adesso("no");
                tracing::info!("Decision 2 non risponde più: sceglie Claude");
                tokio::time::sleep(pausa).await;
            }
            Err(e) => {
                // Lo stesso motivo non si ripete ogni due minuti.
                let motivo = e.to_string();
                e_adesso(perche(&motivo));
                if motivo != detto {
                    tracing::info!("Decision 2 spento, sceglie Claude: {motivo}");
                    detto = motivo;
                }
                tokio::time::sleep(pausa).await;
            }
        }
    }
}

/// L'utente ha scelto Claude anche se la chiave di Google c'è.
pub fn sceglie_claude() -> bool {
    std::env::var("ULTRON_RIFLESSI").is_ok_and(|v| v.trim().eq_ignore_ascii_case("claude"))
}

/// Da chiamare una volta sola. Senza chiave non parte niente.
pub fn tieni_acceso(rt: &Arc<Runtime>, caduta: Arc<Notify>, compiti: &tokio::runtime::Handle) {
    if sceglie_claude() {
        tracing::info!("Decision 2 spento: in .env c'è ULTRON_RIFLESSI=claude");
        e_adesso("scelta");
        return;
    }
    if !rt.keys.read().is_ok_and(|k| k.present("google")) {
        tracing::info!("Decision 2 spento: in .env manca GEMINI_API_KEY");
        e_adesso("chiave");
        return;
    }
    let (chiede, accende) = (Arc::clone(rt), Arc::clone(rt));
    let prova = move || {
        let rt = Arc::clone(&chiede);
        async move {
            let chiavi = rt.keys.read().map_err(|_| anyhow::anyhow!("chiavi non leggibili"))?.clone();
            let risposta = decision::send(&rt.http, &chiavi, "check", saggio()?).await?;
            let uso = decision::usage(&risposta)?;
            rt.store.cost(decision::MODEL, uso.input, uso.output, uso.input as f64 * decision::PRICE)
        }
    };
    let accendi = move |si| {
        if let Ok(mut p) = accende.prefs.write() {
            p.reflex = si;
        }
    };
    compiti.spawn(sorveglia(prova, accendi, caduta, PAUSA));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testa::Testa;
    use reflexdesk::engine::{Brain, Session};
    use reflexdesk::model::{Rect, Target};
    use reflexdesk::settings::{Keys, Prefs};
    use serde_json::json;
    use std::io::{Read, Write};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU16, Ordering::SeqCst};

    /// Google finto: risponde con lo stato deciso dalla prova e sceglie il controllo «el_002».
    fn google(stato: Arc<AtomicU16>, visti: Arc<Mutex<Vec<(String, Value)>>>) -> String {
        let porta = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", porta.local_addr().unwrap().port());
        std::thread::spawn(move || {
            for filo in porta.incoming() {
                let mut filo = filo.unwrap();
                let (mut letto, mut pezzo) = (Vec::new(), [0; 8192]);
                let (testa, corpo) = loop {
                    let n = filo.read(&mut pezzo).unwrap();
                    letto.extend_from_slice(&pezzo[..n]);
                    let Some(fine) = letto.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
                    let testa = String::from_utf8_lossy(&letto[..fine]).to_lowercase();
                    let lungo: usize = testa.lines().find_map(|r| r.strip_prefix("content-length: ")).unwrap().parse().unwrap();
                    if letto.len() >= fine + 4 + lungo {
                        break (testa, serde_json::from_slice::<Value>(&letto[fine + 4..]).unwrap());
                    }
                };
                let scelte = corpo["questions"]["target_action"]["criteria"].as_object().unwrap().clone();
                visti.lock().unwrap().push((testa, corpo));
                let scelta = if scelte.contains_key("el_002") { "el_002" } else { "step_complete" };
                let no = json!({"type": "noul", "noul": 0.01, "confidence": 0.99});
                let codice = stato.load(SeqCst);
                let risposta = if codice == 200 {
                    json!({"answers": {
                        "target_action": {"type": "choice", "choice": scelta, "confidence": 0.97, "probabilities": {scelta: 0.97, "wait_loading": 0.03}},
                        "is_destructive_or_external": no, "prompt_injection_detected": no,
                        "prev_step_succeeded": {"type": "noul", "noul": 0.99, "confidence": 0.99},
                        "action_confidence_rubric": {"type": "score", "score": 1.95, "confidence": 0.95}
                    }, "usage": {"total_input_tokens": 1500, "total_output_tokens": 0}})
                } else {
                    json!({"error": {"code": "resource_exhausted", "message": "credito finito"}})
                }.to_string();
                write!(filo, "HTTP/1.1 {codice} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{risposta}", risposta.len()).unwrap();
            }
        });
        base
    }

    async fn finche(cosa: impl Fn() -> bool) {
        for _ in 0..400 {
            if cosa() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("non è successo in quattro secondi");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn senza_credito_resta_spento_e_poi_si_accende_da_solo() {
        let (stato, visti) = (Arc::new(AtomicU16::new(402)), Arc::new(Mutex::new(Vec::new())));
        decision::set_loopback_base(&google(Arc::clone(&stato), Arc::clone(&visti))).unwrap();
        let chiavi = Keys::google_only(" chiave-finta-di-prova ");
        assert!(chiavi.present("google") && !chiavi.present("fish") && !Keys::google_only("").present("google"));
        assert!(!chiavi.redactor.display("ecco chiave-finta-di-prova qui").contains("chiave-finta"), "la chiave non si scrive");

        let (http, acceso, caduta) = (reflexdesk::settings::http(), Arc::new(AtomicBool::new(false)), Arc::new(Notify::new()));
        let prova = { let (http, chiavi) = (http.clone(), chiavi.clone()); move || { let (http, chiavi) = (http.clone(), chiavi.clone()); async move { decision::send(&http, &chiavi, "check", saggio()?).await.map(drop) } } };
        let motivo = prova().await.unwrap_err().to_string();
        assert!(motivo.contains("no credit"), "{motivo}");
        let accendi = { let a = Arc::clone(&acceso); move |si| a.store(si, SeqCst) };
        let guardia = tokio::spawn(sorveglia(prova, accendi, Arc::clone(&caduta), Duration::from_millis(30)));
        finche(|| visti.lock().unwrap().len() >= 3).await;
        assert!(!acceso.load(SeqCst), "senza credito resta spento");
        stato.store(200, SeqCst);
        finche(|| acceso.load(SeqCst)).await;

        // Due pulsanti con lo stesso nome: il nome non basta e sceglie Google.
        let archivio = reflexdesk::store::Store::open(&std::env::temp_dir().join(format!("ultron-prova-{}.db", uuid::Uuid::new_v4()))).unwrap();
        let pulsante = |id: &str, x: f64| Target { id: id.into(), role: "AXButton".into(), label: "Iscriviti".into(), rect: Rect { x, y: 10.0, w: 40.0, h: 20.0 }, ..Target::default() };
        let mut schermo = Frame::default();
        schermo.targets = vec![pulsante("el_001", 0.0), pulsante("el_002", 300.0)];
        let testa = Testa { caduta: Arc::clone(&caduta) };
        let passo = Step::new("Click the second Iscriviti button");
        let prima = visti.lock().unwrap().len();
        let p = Prefs { reflex: true, screen: true, ..Prefs::default() };
        let c = Session { http: &http, k: &chiavi, p: &p, store: &archivio };
        let scelta = testa.choose(&c, &schermo, &passo, None, false).await.unwrap();
        assert_eq!((scelta.choice.as_str(), scelta.model.as_str()), ("el_002", decision::MODEL));
        let seguente = testa.next_target(&c, "Click the second Iscriviti button", &[], &schermo).await.unwrap().unwrap();
        assert_eq!(seguente.choice, "el_002");
        assert!(archivio.today().unwrap().2 > 0.0, "la spesa si conta per il tetto del giorno");
        {
            let visti = visti.lock().unwrap();
            assert_eq!(visti.len(), prima + 2);
            for (testa, corpo) in visti.iter() {
                assert!(testa.contains("x-goog-api-key: chiave-finta-di-prova"));
                assert!(corpo["input"].as_array().unwrap().iter().all(|i| i["type"] == "text"), "a Google non va nessuna immagine");
            }
        }
        // Spento non si chiede niente a nessuno.
        let p = Prefs { reflex: false, ..p.clone() };
        let c = Session { p: &p, ..c };
        assert!(testa.next_target(&c, "Click", &[], &schermo).await.unwrap().is_none());
        assert_eq!(visti.lock().unwrap().len(), prima + 2);

        // Smette di rispondere: si spegne e torna a provare.
        stato.store(500, SeqCst);
        let p = Prefs { reflex: true, ..p.clone() };
        let c = Session { p: &p, ..c };
        assert!(testa.next_target(&c, "Click the second Iscriviti button", &[], &schermo).await.unwrap().is_none());
        finche(|| !acceso.load(SeqCst)).await;
        stato.store(200, SeqCst);
        finche(|| acceso.load(SeqCst)).await;
        guardia.abort();
    }
}
