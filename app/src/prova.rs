//! Prove dal vivo: le stesse frasi che direbbe una persona, scritte o registrate, sul desktop vero.
//! `ULTRON_PROVA` indica un file JSON con i passi, `ULTRON_PROVA_ESITI` dove scrivere com'è andata.

use crate::regia::Regia;
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::json;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc as sync;
use std::time::{Duration, Instant};
use tauri::AppHandle;
use tokio::sync::mpsc;

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Passo {
    di: Option<String>,
    wav: Option<PathBuf>,
    /// La finestra che deve trovarsi davanti alla fine.
    app: Option<String>,
    /// Una parte dell'indirizzo che deve trovarsi aperto alla fine.
    url: Option<String>,
    /// Un comando di shell alla fine del passo, per esempio una schermata.
    poi: Option<String>,
    /// Interrompe la richiesta dopo questi millisecondi.
    ferma_dopo: Option<u64>,
    /// Quando Ultron chiede conferma, risponde così: una frase, oppure una registrazione.
    risposta: Option<String>,
    /// Una registrazione che entra nel microfono mentre Ultron parla, come l'eco delle casse.
    intanto: Option<PathBuf>,
    /// Una seconda richiesta fatta mentre la prima è ancora in corso, dopo questi millisecondi.
    accanto: Option<(u64, String)>,
    pausa: Option<u64>,
    /// Preme «\\» due volte e controlla che il microfono cambi.
    tocco: bool,
}

pub struct Prove {
    passi: Vec<Passo>,
    voce: Option<sync::Sender<Vec<f32>>>,
    esiti: PathBuf,
}

pub fn prepara() -> Result<(Option<Prove>, Option<sync::Receiver<Vec<f32>>>)> {
    let Some(file) = std::env::var_os("ULTRON_PROVA") else { return Ok((None, None)) };
    let passi: Vec<Passo> = serde_json::from_str(std::fs::read_to_string(file)?.trim_start_matches('\u{feff}')).context("prova non leggibile")?;
    let esiti = std::env::var_os("ULTRON_PROVA_ESITI").map(PathBuf::from).context("manca ULTRON_PROVA_ESITI")?;
    if !passi.iter().any(|p| p.wav.is_some()) {
        return Ok((Some(Prove { passi, voce: None, esiti }), None));
    }
    let (fuori, microfono) = sync::channel();
    let (voce, frasi) = sync::channel::<Vec<f32>>();
    std::thread::spawn(move || {
        const PEZZO: usize = 512;
        let (da, mut n) = (Instant::now(), 0u64);
        let mut in_corso = std::collections::VecDeque::new();
        loop {
            if let Ok(frase) = frasi.try_recv() {
                in_corso.extend(frase);
            }
            // Un fruscio leggero, come in una stanza silenziosa.
            let pezzo: Vec<f32> = (0..PEZZO).map(|i| in_corso.pop_front().unwrap_or(0.0) + if (i as u64 * 7 + n).is_multiple_of(3) { 0.0003 } else { -0.0002 }).collect();
            if fuori.send(pezzo).is_err() {
                return;
            }
            n += 1;
            std::thread::sleep(Duration::from_millis(n * PEZZO as u64 / 16).saturating_sub(da.elapsed()));
        }
    });
    Ok((Some(Prove { passi, voce: Some(voce), esiti }), Some(microfono)))
}

fn campioni(file: &Path) -> Result<Vec<f32>> {
    let b = std::fs::read(file).with_context(|| format!("Non riesco a leggere {}", file.display()))?;
    ensure!(b.len() > 44 && &b[..4] == b"RIFF" && &b[8..12] == b"WAVE", "{} non è un file WAV", file.display());
    let numero = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize;
    let mut at = 12;
    while at + 8 <= b.len() {
        let (nome, lungo, corpo) = (&b[at..at + 4], numero(at + 4), at + 8);
        if nome == b"data" {
            return Ok(b[corpo..(corpo + lungo).min(b.len())].as_chunks::<2>().0.iter().map(|c| f32::from(i16::from_le_bytes(*c)) / 32_768.0).collect());
        }
        at = corpo + lungo + lungo % 2;
    }
    bail!("{} non contiene audio", file.display())
}

impl Prove {
    pub async fn esegui(self, regia: Arc<Regia>, app: AppHandle) {
        if let Err(e) = self.tutte(&regia).await {
            tracing::error!("Prova interrotta: {e:#}");
        }
        if std::env::var_os("ULTRON_PROVA_RESTA").is_none() {
            crate::chiudi(&app);
        }
    }

    async fn tutte(&self, regia: &Arc<Regia>) -> Result<()> {
        let (tx, mut resoconti) = mpsc::unbounded_channel();
        regia.racconta(tx);
        let mut esiti = std::fs::File::create(&self.esiti)?;
        if self.voce.is_some() {
            let da = Instant::now();
            while !regia.voce.ascolto.ui_state().ready {
                ensure!(da.elapsed() < Duration::from_secs(60), "ascolto non pronto: {:?}", regia.voce.ascolto.ui_state().last_error);
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            regia.microfono(true);
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        for passo in &self.passi {
            let mut fine_parlato = Instant::now();
            if let Some(testo) = &passo.di {
                regia.richiesta(testo);
            } else if let (Some(wav), Some(voce)) = (&passo.wav, &self.voce) {
                let suoni = campioni(wav)?;
                let ultima = suoni.chunks(320).rposition(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt() > 0.01).map_or(0, |a| (a + 1) * 320);
                fine_parlato += Duration::from_millis(ultima as u64 / 16);
                voce.send(suoni[..ultima].to_vec())?;
            } else if passo.tocco {
                let prima = regia.voce.ascolto.is_listening();
                let da = Instant::now();
                crate::tasto::prova();
                while regia.voce.ascolto.is_listening() == prima && da.elapsed() < Duration::from_secs(2) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                writeln!(esiti, "{}", json!({"tocco": regia.voce.ascolto.is_listening() != prima, "acceso": !prima, "ms": da.elapsed().as_millis() as u64}))?;
                continue;
            } else {
                tokio::time::sleep(Duration::from_millis(passo.pausa.unwrap_or(500))).await;
                continue;
            }
            let da = Instant::now();
            if let Some(ms) = passo.ferma_dopo {
                tokio::time::sleep(Duration::from_millis(ms)).await;
                let prima = Instant::now();
                regia.ferma();
                tracing::info!("Fermato in {} ms", prima.elapsed().as_millis());
            }
            let intanto = async {
                let Some((wav, voce)) = passo.intanto.as_ref().zip(self.voce.as_ref()) else { return Ok(()) };
                while !regia.voce.ascolto.speech_guard().is_speaking() && da.elapsed() < Duration::from_secs(20) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                anyhow::Ok(voce.send(campioni(wav)?)?)
            };
            let risponde = async {
                let Some(risposta) = &passo.risposta else { return Ok(()) };
                while regia.stato() != "chiede" {
                    if da.elapsed() > Duration::from_secs(30) {
                        return Ok(());
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                tokio::time::sleep(Duration::from_millis(1500)).await;
                match (&self.voce, risposta.ends_with(".wav")) {
                    (Some(voce), true) => voce.send(campioni(Path::new(risposta))?)?,
                    _ => regia.richiesta(risposta),
                }
                anyhow::Ok(())
            };
            let attesa = async {
                let Some((dopo, altra)) = &passo.accanto else { return tokio::time::timeout(Duration::from_secs(50), resoconti.recv()).await };
                tokio::time::sleep(Duration::from_millis(*dopo)).await;
                regia.richiesta(altra);
                let primo = tokio::time::timeout(Duration::from_secs(50), resoconti.recv()).await.ok().flatten();
                let _ = writeln!(esiti, "{}", json!({"arrivato_prima": primo}));
                tokio::time::timeout(Duration::from_secs(50), resoconti.recv()).await
            };
            let (r, a, b) = tokio::join!(attesa, intanto, risponde);
            a.and(b)?;
            let r = r.ok().flatten();
            let dopo_parlato = fine_parlato.elapsed().as_millis() as u64;
            // Una pagina cambia indirizzo un attimo dopo il clic.
            let mut davanti = regia.motore.davanti().await.unwrap_or_default();
            let giusta = |d: &crate::motore::Davanti| {
                passo.app.as_ref().is_none_or(|a| d.app.eq_ignore_ascii_case(a)) && passo.url.as_ref().is_none_or(|u| d.indirizzo.contains(u.as_str()))
            };
            let controllo = Instant::now();
            while !giusta(&davanti) && controllo.elapsed() < Duration::from_secs(3) {
                tokio::time::sleep(Duration::from_millis(100)).await;
                davanti = regia.motore.davanti().await.unwrap_or_default();
            }
            let bene = r.is_some() && giusta(&davanti);
            let totale = r.as_ref().map(|r| r.totale_ms);
            writeln!(esiti, "{}", json!({
                "bene": bene, "passo": passo.di.clone().or_else(|| passo.wav.as_ref().map(|w| w.display().to_string())), "esito": r,
                "ms_da_fine_parlato": passo.wav.is_some().then(|| dopo_parlato.saturating_sub(totale.unwrap_or(0))), "arrivato_dopo_ms": controllo.elapsed().as_millis() as u64,
                "app": davanti.app, "titolo": davanti.titolo, "url": davanti.indirizzo,
            }))?;
            if let Some(comando) = &passo.poi {
                let _ = crate::sistema::a_riga_di_comando(comando).status().await;
            }
            while regia.voce.parla() && da.elapsed() < Duration::from_secs(40) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            tokio::time::sleep(Duration::from_millis(passo.pausa.unwrap_or(500))).await;
            if passo.intanto.is_some() {
                tokio::time::sleep(Duration::from_millis(2500)).await;
                let eco = resoconti.try_recv().ok();
                writeln!(esiti, "{}", json!({"eco": eco, "sentito": regia.voce.ascolto.ui_state().last_heard}))?;
            }
        }
        writeln!(esiti, "{}", json!({"fine": true}))?;
        Ok(())
    }
}
