//! Ascolto sul computer e voce di Fish Audio. Le frasi vanno in coda: la seconda si scarica mentre si
//! sente la prima, così fra una e l'altra non c'è silenzio.

use anyhow::Result;
use buadive_core::config::{AppConfig, FISH_MODEL_DRAMA, FISH_MODEL_FREE, FISH_MODEL_PRO, VoiceConfig, VoiceFeedbackMode, VoiceProfile};
use buadive_core::steer::SteeringHub;
use buadive_core::italian::plain;
use buadive_voice::{FishSpeaker, SpeakOutcome, VoiceEngine};
use parking_lot::{Mutex, RwLock};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, mpsc};

/// La voce di Ultron: «Enzo», registrata da una persona vera e in licenza su Fish Audio.
pub const VOCE: &str = "9ef642777cf34d59b4ba1c4a74fe43e4";

/// Una frase che arriva più tardi non serve più a nessuno.
const ATTESA: Duration = Duration::from_secs(12);

/// Quante frasi si chiedono a Fish Audio nello stesso momento.
const INSIEME: usize = 3;

struct Battuta {
    giro: u64,
    /// Con quale voce: cambiandola a metà, una frase già pronta resta com'era.
    cfg: Arc<AppConfig>,
    /// Com'è scritta a schermo.
    scritta: String,
    /// Come va letta: con i numeri in lettere.
    testo: String,
    pronta: tokio::task::JoinHandle<Result<()>>,
    decisa: Instant,
}

/// Una frase letta ad alta voce, e quando è finita.
struct Detta {
    testo: String,
    /// Tutte le lettere di fila: «Invia» torna dal microfono anche come «In via».
    lettere: String,
    finita: Option<Instant>,
}

pub enum Suono {
    Inizia(String),
    Finita,
    Errore(String),
}

#[derive(Clone)]
pub struct Voce {
    pub ascolto: VoiceEngine,
    pub eventi: SteeringHub,
    speaker: FishSpeaker,
    cfg: Arc<RwLock<Arc<AppConfig>>>,
    coda: mpsc::UnboundedSender<Battuta>,
    giro: Arc<AtomicU64>,
    sospese: Arc<AtomicUsize>,
    zitta: Arc<Notify>,
    fisse: Arc<RwLock<std::collections::HashSet<String>>>,
    dette: Arc<Mutex<VecDeque<Detta>>>,
    /// Fish Audio rifiuta troppe richieste insieme: una spiegazione lunga ne fa partire anche dieci.
    insieme: Arc<tokio::sync::Semaphore>,
}

/// La chiave di Fish Audio, tolta dall'ambiente all'avvio: i processi di Claude non la vedono.
pub static CHIAVE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub fn impostazioni(cartella: &Path) -> AppConfig {
    let file = |nome: &str| cartella.join("voce").join(nome).to_string_lossy().into_owned();
    let voce = std::env::var("ULTRON_VOCE").ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| VOCE.to_owned());
    AppConfig {
        fish_api_key: CHIAVE.get().cloned().unwrap_or_default(),
        fish_voice_ultron: voce,
        voice_samples_dir: cartella.join("voci"),
        fish_model: match std::env::var("ULTRON_VOCE_MODELLO").as_deref() {
            Ok(FISH_MODEL_DRAMA) => FISH_MODEL_DRAMA,
            Ok(FISH_MODEL_FREE) => FISH_MODEL_FREE,
            _ => FISH_MODEL_PRO,
        }.to_owned(),
        active_voice_profile: VoiceProfile::Ultron,
        fish_tts_enabled: true,
        voice: VoiceConfig {
            enabled: true,
            always_listening: false,
            transcribe_dll_path: file(buadive_core::paths::TRANSCRIBE_LIB),
            stt_model_path: file("cohere-transcribe-2.0-Q4_K_M.gguf"),
            vad_model_path: file("silero_vad.onnx"),
            feedback_mode: VoiceFeedbackMode::Conversational,
            idle_unload_secs: 0,
            ..VoiceConfig::default()
        },
        ..AppConfig::default()
    }
}

/// Una frase senza le parole di una o due lettere: «passa a Ultron» torna dal microfono come «passa Ultron».
fn essenziale(testo: &str) -> String {
    let testo = plain(testo);
    format!(" {} ", testo.split(' ').filter(|p| p.chars().count() > 2).collect::<Vec<_>>().join(" "))
}

/// Quello che si è sentito da `da` è cominciato mentre la nostra frase si sentiva ancora.
fn insieme(finita: Option<Instant>, da: Option<Instant>, coda: Duration) -> bool {
    match (finita, da) {
        (None, _) => true,
        (Some(fine), Some(da)) => da <= fine + coda,
        (Some(fine), None) => fine.elapsed() < Duration::from_millis(2500),
    }
}

fn lettere(testo: &str) -> String {
    plain(testo).split(' ').collect()
}

/// `sentito` è un pezzo di quello che abbiamo detto, anche scritto male: basta una parola lunga in comune.
fn e_nostro(nostre: &str, sentito: &str) -> bool {
    let tutto = lettere(sentito);
    tutto.len() >= 3 && nostre.contains(&tutto) || plain(sentito).split(' ').any(|p| p.len() >= 4 && nostre.contains(p))
}

impl Voce {
    /// `suono` sostituisce il microfono con una registrazione, per le prove.
    pub fn nuova(cartella: &Path, suono: Option<std::sync::mpsc::Receiver<Vec<f32>>>, avviso: Arc<dyn Fn(Suono) + Send + Sync>) -> Self {
        let cfg = Arc::new(impostazioni(cartella));
        let eventi = SteeringHub::new();
        let ascolto = match suono {
            Some(suono) => VoiceEngine::start_hearing(cfg.voice.clone(), eventi.clone(), suono),
            None => VoiceEngine::start(cfg.voice.clone(), eventi.clone()),
        };
        // I nomi delle app installate aiutano a correggere quello che il microfono sente male.
        ascolto.corrector().set_installed_apps(crate::sistema::app_installate());
        let speaker = FishSpeaker::new(ascolto.speech_guard().clone());
        let (coda, mut arrivi) = mpsc::unbounded_channel::<Battuta>();
        let voce = Self {
            ascolto, eventi, speaker, cfg: Arc::new(RwLock::new(cfg)), coda,
            giro: Arc::default(), sospese: Arc::default(), zitta: Arc::default(), fisse: Arc::default(), dette: Arc::default(), insieme: Arc::new(tokio::sync::Semaphore::new(INSIEME)),
        };
        let mia = voce.clone();
        tokio::spawn(async move {
            while let Some(b) = arrivi.recv().await {
                if let Err(e) = mia.recita(b, &avviso).await {
                    tracing::warn!("La voce non parte: {e:#}");
                    avviso(Suono::Errore(format!("{e:#}")));
                }
                if mia.sospese.fetch_sub(1, SeqCst) == 1 {
                    avviso(Suono::Finita);
                }
            }
        });
        voce
    }

    async fn recita(&self, b: Battuta, avviso: &Arc<dyn Fn(Suono) + Send + Sync>) -> Result<()> {
        let valida = || b.giro == self.giro.load(SeqCst);
        let pronta = async {
            let mut pronta = b.pronta;
            let scade = tokio::time::Instant::now() + ATTESA;
            loop {
                if !valida() {
                    pronta.abort();
                    return Ok(false);
                }
                tokio::select! {
                    _ = self.zitta.notified() => {}
                    _ = tokio::time::sleep_until(scade) => {
                        pronta.abort();
                        anyhow::bail!("Fish Audio non risponde");
                    }
                    esito = &mut pronta => return esito.map_err(anyhow::Error::from).and_then(|e| e).map(|()| true),
                }
            }
        }.await?;
        if !pronta || !valida() {
            return Ok(());
        }
        tracing::info!("Voce: {} caratteri, si sentono dopo {} ms", b.testo.chars().count(), b.decisa.elapsed().as_millis());
        avviso(Suono::Inizia(crate::italiano::senza_regia(&b.scritta)));
        {
            let detto = crate::italiano::senza_regia(&b.testo);
            let mut dette = self.dette.lock();
            dette.push_back(Detta { testo: essenziale(&detto), lettere: lettere(&detto), finita: None });
            if dette.len() > 16 {
                dette.pop_front();
            }
        }
        let esito = self.speaker.speak_as(&b.cfg, VoiceProfile::Ultron, &b.testo).await;
        if let Some(ultima) = self.dette.lock().back_mut() {
            ultima.finita = Some(Instant::now());
        }
        if !self.fisse.read().contains(&b.testo) {
            self.speaker.forget(&b.cfg, VoiceProfile::Ultron, &b.testo);
        }
        if esito? == SpeakOutcome::Interrupted && valida() {
            // Qualcuno ha parlato sopra. Prima di andare avanti si aspetta di sapere che cosa ha detto.
            let (da, mut silenzio) = (Instant::now(), Instant::now());
            while valida() && silenzio.elapsed() < Duration::from_millis(1200) && da.elapsed() < Duration::from_secs(8) {
                tokio::time::sleep(Duration::from_millis(50)).await;
                if !self.ascolto.ui_state().partial_transcript.is_empty() {
                    silenzio = Instant::now();
                }
            }
        }
        Ok(())
    }

    /// `sentito` sono parole nostre, tornate nel microfono dalle casse: cominciavano (`da`) mentre
    /// parlavamo ancora. La stessa frase detta dopo è dell'utente.
    pub fn ripete(&self, sentito: &str, da: Option<Instant>) -> bool {
        essenziale(sentito).trim().contains(' ') && self.eco(sentito, da)
    }

    fn eco(&self, sentito: &str, da: Option<Instant>) -> bool {
        let sentito = essenziale(sentito);
        let dette = self.dette.lock();
        // Quello che torna dalle casse può stare a cavallo di due pezzi della stessa frase.
        !sentito.trim().is_empty() && dette.iter().enumerate().any(|(i, d)| {
            insieme(d.finita, da, Duration::from_millis(350))
                && (d.testo.contains(&sentito) || i > 0 && format!("{}{}", dette[i - 1].testo.trim_end(), d.testo).contains(&sentito))
        })
    }

    /// Per le conferme, dove sbagliare costa: `sentito` è cominciato mentre facevamo la domanda.
    pub fn sopra(&self, da: Option<Instant>) -> bool {
        self.dette.lock().iter().any(|d| insieme(d.finita, da, Duration::from_millis(700)))
    }

    /// Per il registro: quanto prima è cominciato e da quanto abbiamo finito le ultime frasi.
    pub fn quando(&self, da: Option<Instant>) -> String {
        let fa = |q: Option<Instant>| q.map_or("in corso".into(), |q| format!("{} ms fa", q.elapsed().as_millis()));
        format!(", cominciato {}, nostre: {}", fa(da), self.dette.lock().iter().rev().take(2).map(|d| format!("{} {}", d.lettere, fa(d.finita))).collect::<Vec<_>>().join(", "))
    }

    /// La domanda contiene quelle parole una dopo l'altra: su un pulsante «Sì, invia» nemmeno
    /// «Sì, invia» è una risposta, finché la domanda si sente.
    pub fn sopra_identico(&self, sentito: &str, da: Option<Instant>) -> bool {
        let tutto = lettere(sentito);
        self.dette.lock().iter().any(|d| insieme(d.finita, da, Duration::from_millis(700)) && d.lettere.contains(&tutto))
    }

    /// Come `sopra`, e per di più sono parole della domanda.
    pub fn sopra_uguale(&self, sentito: &str, da: Option<Instant>) -> bool {
        self.dette.lock().iter().any(|d| insieme(d.finita, da, Duration::from_millis(700)) && e_nostro(&d.lettere, sentito))
    }

    pub fn di(&self, testo: &str) {
        let testo = testo.trim();
        // Le frasi fisse sono già sul Mac intere. Le altre si sentono solo quando sono arrivate tutte: a pezzi
        // la prima parte presto e il resto arriva mentre si ascolta.
        let pezzi = if self.fisse.read().contains(testo) { vec![testo] } else { buadive_voice::pieces(testo) };
        for pezzo in pezzi.into_iter().filter(|p| !p.is_empty()) {
            self.in_coda(pezzo);
        }
    }

    fn in_coda(&self, testo: &str) {
        self.sospese.fetch_add(1, SeqCst);
        let letta = if self.fisse.read().contains(testo) { testo.to_owned() } else { crate::numeri::a_voce(testo) };
        let cfg = self.cfg();
        let (speaker, sua, frase) = (self.speaker.clone(), Arc::clone(&cfg), letta.clone());
        let insieme = Arc::clone(&self.insieme);
        let pronta = tokio::spawn(async move {
            let mut prove = 0;
            loop {
                let esito = {
                    let _posto = insieme.acquire().await?;
                    speaker.prepare(&sua, VoiceProfile::Ultron, &[&frase], None).await
                };
                match esito {
                    Err(e) if prove < 4 && format!("{e:#}").contains("429") => {
                        prove += 1;
                        tokio::time::sleep(Duration::from_millis(400 * prove)).await;
                    }
                    esito => return esito,
                }
            }
        });
        let _ = self.coda.send(Battuta { giro: self.giro.load(SeqCst), cfg, scritta: testo.to_owned(), testo: letta, pronta, decisa: Instant::now() });
    }

    /// Smette subito e scarta quello che era in coda.
    pub fn zitta(&self) {
        self.giro.fetch_add(1, SeqCst);
        self.zitta.notify_waiters();
        self.speaker.stop();
    }

    pub fn parla(&self) -> bool {
        self.sospese.load(SeqCst) > 0
    }

    fn cfg(&self) -> Arc<AppConfig> {
        Arc::clone(&self.cfg.read())
    }

    /// La voce che si sente adesso, e il suo modello.
    pub fn in_uso(&self) -> (String, String) {
        let cfg = self.cfg();
        (cfg.fish_voice_ultron.clone(), cfg.fish_model.clone())
    }

    /// Da adesso si parla con un'altra voce. Prima le si fa leggere `frase`, la prossima che si dirà: se Fish
    /// Audio la rifiuta, o se intanto `ancora` dice di no, resta quella di prima.
    pub async fn cambia(&self, voce: &str, frase: &str, ancora: impl Fn() -> bool) -> Result<bool> {
        let nuova = Arc::new(AppConfig { fish_voice_ultron: voce.to_owned(), ..(*self.cfg()).clone() });
        for pezzo in buadive_voice::pieces(frase) {
            self.speaker.prepare(&nuova, VoiceProfile::Ultron, &[&crate::numeri::a_voce(pezzo)], None).await?;
        }
        if !ancora() {
            return Ok(false);
        }
        *self.cfg.write() = nuova;
        self.fisse.write().clear();
        Ok(true)
    }

    /// Scarica una volta sola le frasi di tutti i giorni, così partono senza aspettare la rete.
    pub async fn frasi_fisse(&self, cartella: PathBuf, frasi: Vec<String>) {
        let cfg = self.cfg();
        for frase in frasi {
            if let Err(e) = self.speaker.prepare(&cfg, VoiceProfile::Ultron, &[&frase], Some(&cartella)).await {
                tracing::warn!("Frase non pronta: {e:#}");
                return;
            }
            let mut fisse = self.fisse.write();
            // Intanto la voce è cambiata: queste non si diranno più.
            if !Arc::ptr_eq(&cfg, &self.cfg()) {
                return;
            }
            fisse.insert(frase);
        }
        tracing::info!("Frasi pronte");
    }

    /// La frase è già sul Mac e parte senza aspettare la rete.
    pub fn subito_pronta(&self, frase: &str) -> bool {
        self.fisse.read().contains(frase)
    }

    pub fn ha_la_chiave(&self) -> bool {
        self.cfg().fish_key().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::{e_nostro, essenziale, lettere};

    #[test]
    fn l_eco_si_riconosce_anche_se_perde_una_sillaba() {
        let domanda = lettere("Premo Invia?");
        assert!(["In via", "Invia.", "Premo in via", "Prima invia", "Premo Invia?"].iter().all(|e| e_nostro(&domanda, e)));
        assert!(["Sì", "No", "Ok", "Certo", "Va bene, mandalo", "Apri Gmail"].iter().all(|e| !e_nostro(&domanda, e)));
        let detto = essenziale("Per agire basta dire \"passa a Ultron\", e ci pensa lui.");
        assert!(detto.contains(&essenziale("Passa Ultron.")) && detto.contains(&essenziale("passa a Ultron")));
        assert!(!detto.contains(&essenziale("Apri YouTube")));
    }
}
