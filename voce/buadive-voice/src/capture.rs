use crate::corrector::ContextSpeechCorrector;
use crate::ffi::TranscribeEngine;
use crate::resampler::Resampler16k;
use crate::ring::AudioRingBuffer;
use crate::silero::VadEngine;
use crate::speaker::{SpeakerProfile, SpeakerVerifier};
use buadive_core::italian;
use crate::speech_out::{asks_after_a_stop, is_italian_stop, SpeechFeedbackGuard};
use crate::steerer::{classify_speech_signal, IncrementalWordSteerer, SteerDecision};
use anyhow::{anyhow, Result};
use buadive_core::{SteerEvent, SteerSignal, SteeringHub, VoiceConfig};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use parking_lot::{Mutex, RwLock};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub struct VoiceUiState {
    pub ready: bool,
    pub listening: bool,
    /// True when the local STT model was automatically unloaded after inactivity to free RAM.
    /// Pressing the mic shortcut reloads it seamlessly on demand.
    pub unloaded_idle: bool,
    /// True during the brief ~500ms window while an unloaded STT model is reloading into RAM.
    pub reloading: bool,
    pub mic_name: String,
    pub backend_label: String,
    pub partial_transcript: String,
    pub last_heard: String,
    /// When the last finished sentence began to be spoken.
    pub heard_from: Option<Instant>,
    pub rms_level: f32,
    pub waveform: [f32; 16],
    pub last_error: Option<String>,
}

enum VoiceCmd {
    Reload(VoiceConfig),
    StartListening,
    StopListening,
    SetDevice(Option<String>),
    Shutdown,
}

/// Enumerates all Windows WASAPI input microphones (deduplicated, with the system default listed first).
pub fn list_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    let default_name = host
        .default_input_device()
        .and_then(|d| d.name().ok());
    let mut names = Vec::new();
    if let Some(ref def) = default_name {
        names.push(def.clone());
    }
    if let Ok(devs) = host.input_devices() {
        for d in devs {
            if let Ok(name) = d.name()
                && !name.trim().is_empty()
                && !names.iter().any(|existing| existing == &name)
            {
                names.push(name);
            }
        }
    }
    names
}

fn select_input_device(preferred: Option<&str>) -> Result<cpal::Device> {
    let host = cpal::default_host();
    if let Some(target) = preferred.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(devs) = host.input_devices() {
            for d in devs {
                if d.name().ok().as_deref() == Some(target) {
                    return Ok(d);
                }
            }
        }
        tracing::warn!(
            "Preferred microphone {:?} not found; falling back to system default",
            target
        );
    }
    host.default_input_device()
        .ok_or_else(|| anyhow!("no default microphone found"))
}

/// Manages true always-listening local WASAPI microphone capture, anti-aliased 16 kHz resampling,
/// Moonshine Medium / local streaming STT (`transcribe.dll`), pre-speech buffered VAD,
/// and live ~3-word mid-flight steering into `SteeringHub`.
#[derive(Clone)]
pub struct VoiceEngine {
    tx: mpsc::Sender<VoiceCmd>,
    ui_state: Arc<RwLock<VoiceUiState>>,
    listening_flag: Arc<AtomicBool>,
    confirm_intercept: Arc<AtomicBool>,
    confirm_transcript: Arc<RwLock<String>>,
    corrector: ContextSpeechCorrector,
    speech_guard: SpeechFeedbackGuard,
    worker: Arc<Mutex<Option<std::thread::JoinHandle<()>>>>,
}

impl VoiceEngine {
    pub fn start(cfg: VoiceConfig, hub: SteeringHub) -> Self {
        Self::start_with(cfg, hub, None)
    }

    /// Listens to `sound`, 16 kHz mono in real time, instead of a microphone. For `test-heard`.
    pub fn start_hearing(cfg: VoiceConfig, hub: SteeringHub, sound: mpsc::Receiver<Vec<f32>>) -> Self {
        Self::start_with(cfg, hub, Some(sound))
    }

    fn start_with(cfg: VoiceConfig, hub: SteeringHub, sound: Option<mpsc::Receiver<Vec<f32>>>) -> Self {
        let (tx, rx) = mpsc::channel::<VoiceCmd>();
        let ui_state = Arc::new(RwLock::new(VoiceUiState {
            backend_label: "Initializing local STT...".into(),
            ..Default::default()
        }));
        let listening_flag = Arc::new(AtomicBool::new(false));
        let confirm_intercept = Arc::new(AtomicBool::new(false));
        let confirm_transcript = Arc::new(RwLock::new(String::new()));
        let corrector = ContextSpeechCorrector::new();
        let speech_guard = SpeechFeedbackGuard::new(cfg.feedback_mode);

        let ui_bg = Arc::clone(&ui_state);
        let flag_bg = Arc::clone(&listening_flag);
        let confirm_flag_bg = Arc::clone(&confirm_intercept);
        let confirm_text_bg = Arc::clone(&confirm_transcript);
        let corr_bg = corrector.clone();
        let guard_bg = speech_guard.clone();
        let worker = std::thread::Builder::new()
            .name("buadive-voice-worker".into())
            .spawn(move || {
                run_voice_worker(
                    cfg,
                    hub,
                    rx,
                    ui_bg,
                    flag_bg,
                    confirm_flag_bg,
                    confirm_text_bg,
                    corr_bg,
                    guard_bg,
                    sound,
                );
            })
            .ok();

        Self {
            tx,
            ui_state,
            listening_flag,
            confirm_intercept,
            confirm_transcript,
            corrector,
            speech_guard,
            worker: Arc::new(Mutex::new(worker)),
        }
    }

    /// Routes live STT transcripts into the human confirmation popup without sending
    /// `"yes"` / `"no"` as a new agent task into `SteeringHub`.
    pub fn set_confirm_intercept(&self, active: bool) {
        self.confirm_transcript.write().clear();
        self.confirm_intercept.store(active, Ordering::SeqCst);
    }

    /// What was said since the confirmation was asked. It ends with a line break once the sentence is over.
    pub fn confirm_transcript(&self) -> String {
        self.confirm_transcript.read().clone()
    }

    pub fn corrector(&self) -> &ContextSpeechCorrector {
        &self.corrector
    }

    pub fn speech_guard(&self) -> &SpeechFeedbackGuard {
        &self.speech_guard
    }

    pub fn reload(&self, config: VoiceConfig) {
        let _ = self.tx.send(VoiceCmd::Reload(config));
    }

    pub fn start_listening(&self) {
        self.listening_flag.store(true, Ordering::SeqCst);
        let _ = self.tx.send(VoiceCmd::StartListening);
    }

    pub fn stop_listening(&self) {
        self.listening_flag.store(false, Ordering::SeqCst);
        let _ = self.tx.send(VoiceCmd::StopListening);
    }

    /// Preserve the current listening state when selecting an input device.
    pub fn set_input_device(&self, device_name: Option<String>) {
        let _ = self.tx.send(VoiceCmd::SetDevice(device_name));
    }

    pub fn toggle_listening(&self) -> bool {
        if self.is_listening() {
            self.stop_listening();
            false
        } else {
            self.start_listening();
            true
        }
    }

    pub fn is_listening(&self) -> bool {
        self.listening_flag.load(Ordering::SeqCst)
    }

    pub fn ui_state(&self) -> VoiceUiState {
        self.ui_state.read().clone()
    }

    /// Returns once the speech model is out of memory. A process that ends before crashes, because
    /// the graphics library counts what is still loaded.
    pub fn shutdown(&self) {
        self.listening_flag.store(false, Ordering::SeqCst);
        let _ = self.tx.send(VoiceCmd::Shutdown);
        let Some(worker) = self.worker.lock().take() else { return };
        // A model that is still loading cannot be stopped.
        let limit = Instant::now() + Duration::from_secs(3);
        while !worker.is_finished() && Instant::now() < limit {
            std::thread::sleep(Duration::from_millis(10));
        }
        if worker.is_finished() {
            let _ = worker.join();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_voice_worker(
    cfg: VoiceConfig,
    hub: SteeringHub,
    cmd_rx: mpsc::Receiver<VoiceCmd>,
    ui: Arc<RwLock<VoiceUiState>>,
    listening_flag: Arc<AtomicBool>,
    confirm_intercept: Arc<AtomicBool>,
    confirm_transcript: Arc<RwLock<String>>,
    corrector: ContextSpeechCorrector,
    speech_guard: SpeechFeedbackGuard,
    sound: Option<mpsc::Receiver<Vec<f32>>>,
) {
    let mut cfg = cfg;
    // Automatic listening on startup is distinct from turning on the mic.
    // Preserve an explicit activation across model reloads and device changes.
    while let Some(next) = run_with_config(
        &cfg,
        &hub,
        &cmd_rx,
        &ui,
        &listening_flag,
        &confirm_intercept,
        &confirm_transcript,
        &corrector,
        &speech_guard,
        sound.as_ref(),
    ) {
        cfg = next;
    }
}

#[allow(clippy::too_many_arguments)]
fn run_with_config(
    cfg: &VoiceConfig,
    hub: &SteeringHub,
    cmd_rx: &mpsc::Receiver<VoiceCmd>,
    ui: &Arc<RwLock<VoiceUiState>>,
    listening_flag: &Arc<AtomicBool>,
    confirm_intercept: &Arc<AtomicBool>,
    confirm_transcript: &Arc<RwLock<String>>,
    corrector: &ContextSpeechCorrector,
    speech_guard: &SpeechFeedbackGuard,
    sound: Option<&mpsc::Receiver<Vec<f32>>>,
) -> Option<VoiceConfig> {
    speech_guard.set_mode(cfg.feedback_mode);
    let profile = SpeakerProfile::load(&SpeakerProfile::default_path());
    let speaker_verifier = SpeakerVerifier::new(
        cfg.speaker_filter_enabled,
        cfg.speaker_threshold,
        profile,
    );
    let mut engine: Option<TranscribeEngine> = None;
    let mut active_backend_label = String::new();
    let mut unloaded_for_idle = false;
    if cfg.enabled {
        match TranscribeEngine::load_for_voice(cfg) {
            Ok(eng) => {
                let label = format!("{} (transcribe.cpp {})", eng.model_label(), eng.version());
                tracing::info!("Local STT ready: {}", label);
                active_backend_label = label.clone();
                let mut st = ui.write();
                st.ready = true;
                st.unloaded_idle = false;
                st.reloading = false;
                st.backend_label = label;
                st.last_error = None;
                engine = Some(eng);
            }
            Err(e) => {
                tracing::warn!("Local STT unavailable (text steering still active): {e:#}");
                let mut st = ui.write();
                st.ready = false;
                st.unloaded_idle = false;
                st.reloading = false;
                st.backend_label = "Text mode (local speech model unavailable)".into();
                st.last_error = Some(format!("{e:#}"));
            }
        }
    } else {
        let mut st = ui.write();
        st.unloaded_idle = false;
        st.reloading = false;
        st.backend_label = "Voice disabled in settings".into();
    }

    let mut steerer = IncrementalWordSteerer::new(cfg.steer_word_stride);
    let mut vad: Option<VadEngine> = Some(VadEngine::load_or_fallback(
        Path::new(&cfg.vad_model_path),
        cfg.vad_silence_ms.clamp(380, 1100),
        32,
    ));

    let mut selected_device: Option<String> = cfg.input_device.clone();
    let mut idle_since = Instant::now();

    let mut quiet_mic = None;
    if engine.is_some()
        && sound.is_none()
        && crate::echo::microphone_allowed()
        && let Ok(name) = select_input_device(selected_device.as_deref()).and_then(|d| Ok(d.name()?))
    {
        prepare_quiet_mic(&mut quiet_mic, &name);
    }

    // Auto-start true always-listening mode as soon as local STT is ready!
    if engine.is_some() && cfg.always_listening {
        listening_flag.store(true, Ordering::SeqCst);
    }

    loop {
        if listening_flag.load(Ordering::SeqCst) {
            // If the STT model was unloaded during idle standby, reload it seamlessly on demand!
            if engine.is_none() && unloaded_for_idle && cfg.enabled {
                {
                    let mut st = ui.write();
                    st.reloading = true;
                    st.backend_label = "Loading speech model…".into();
                    st.last_error = None;
                }
                match TranscribeEngine::load_for_voice(cfg) {
                    Ok(eng) => {
                        let label = format!("{} (transcribe.cpp {})", eng.model_label(), eng.version());
                        tracing::info!("Reloaded local STT on shortcut wake: {}", label);
                        active_backend_label = label.clone();
                        engine = Some(eng);
                        vad = Some(VadEngine::load_or_fallback(
                            Path::new(&cfg.vad_model_path),
                            cfg.vad_silence_ms.clamp(380, 1100),
                            32,
                        ));
                        unloaded_for_idle = false;
                        let mut st = ui.write();
                        st.ready = true;
                        st.unloaded_idle = false;
                        st.reloading = false;
                        st.backend_label = label;
                    }
                    Err(e) => {
                        tracing::error!("Failed to reload STT model on wake: {e:#}");
                        listening_flag.store(false, Ordering::SeqCst);
                        let mut st = ui.write();
                        st.ready = false;
                        st.reloading = false;
                        st.unloaded_idle = false;
                        st.last_error = Some(format!("Speech reload failed: {e:#}"));
                        continue;
                    }
                }
            }

            let Some(ref mut stt) = engine else {
                listening_flag.store(false, Ordering::SeqCst);
                continue;
            };
            let vad_ref = vad.get_or_insert_with(|| {
                VadEngine::load_or_fallback(
                    Path::new(&cfg.vad_model_path),
                    cfg.vad_silence_ms.clamp(380, 1100),
                    32,
                )
            });

            steerer.reset();
            vad_ref.reset();
            {
                let mut st = ui.write();
                st.listening = true;
                st.partial_transcript.clear();
                st.last_error = None;
            }

            let res = run_continuous_listening(
                stt,
                &mut steerer,
                vad_ref,
                hub,
                ui,
                listening_flag,
                confirm_intercept,
                confirm_transcript,
                cmd_rx,
                &mut selected_device,
                cfg.contextual_correction,
                corrector,
                &speaker_verifier,
                speech_guard,
                sound,
                &mut quiet_mic,
            );

            stt.reset();
            idle_since = Instant::now();
            match res {
                Ok(ListenExit::Reload(cfg)) => return Some(cfg),
                Ok(ListenExit::Shutdown) => {
                    let mut st = ui.write();
                    st.listening = false;
                    st.rms_level = 0.0;
                    st.waveform = [0.0; 16];
                    break;
                }
                Ok(ListenExit::SwitchDevice) => {
                    // Immediately re-enter the loop with the newly selected microphone!
                    continue;
                }
                Ok(ListenExit::Muted) => {
                    let mut st = ui.write();
                    st.listening = false;
                    st.rms_level = 0.0;
                    st.waveform = [0.0; 16];
                }
                Err(e) => {
                    {
                        quiet_mic = None;
                    }
                    tracing::error!("Always-listening mic stream error: {e:#}");
                    {
                        let mut st = ui.write();
                        st.listening = false;
                        st.rms_level = 0.0;
                        st.waveform = [0.0; 16];
                        st.last_error = Some(format!("Mic error: {e:#}"));
                    }
                    // If user did not mute, retry cleanly after a short backoff (e.g. USB mic reconnect)
                    if listening_flag.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_secs(2));
                    }
                }
            }
            continue;
        }

        // Idle / muted: block on commands with 0% CPU usage; if `idle_unload_secs > 0` and
        // the STT model is still loaded in RAM, wake once when the timeout expires to free it!
        let cmd_res = if cfg.idle_unload_secs > 0 && engine.is_some() {
            let limit = Duration::from_secs(cfg.idle_unload_secs);
            let remaining = limit.saturating_sub(idle_since.elapsed());
            if remaining.is_zero() {
                Err(mpsc::RecvTimeoutError::Timeout)
            } else {
                cmd_rx.recv_timeout(remaining)
            }
        } else {
            cmd_rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        };

        match cmd_res {
            Ok(VoiceCmd::Reload(cfg)) => return Some(cfg),
            Ok(VoiceCmd::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if engine.take().is_some() {
                    vad = None;
                    unloaded_for_idle = true;
                    tracing::info!(
                        "Unloaded local STT model after {}s of inactivity to save RAM (will reload on shortcut)",
                        cfg.idle_unload_secs
                    );
                    let mut st = ui.write();
                    st.ready = true;
                    st.unloaded_idle = true;
                    st.reloading = false;
                    st.backend_label = if active_backend_label.is_empty() {
                        "Standby (model unloaded to save RAM)".into()
                    } else {
                        format!("{} · Standby (unloaded)", active_backend_label)
                    };
                }
            }
            Ok(VoiceCmd::StartListening) => {
                if engine.is_some() || (unloaded_for_idle && cfg.enabled) {
                    listening_flag.store(true, Ordering::SeqCst);
                } else {
                    listening_flag.store(false, Ordering::SeqCst);
                }
            }
            Ok(VoiceCmd::SetDevice(dev)) => {
                selected_device = dev;
            }
            Ok(VoiceCmd::StopListening) => {
                idle_since = Instant::now();
                listening_flag.store(false, Ordering::SeqCst);
                let mut st = ui.write();
                st.listening = false;
                st.rms_level = 0.0;
                st.waveform = [0.0; 16];
            }
        }
    }
    None
}

/// Sets up the microphone that leaves out the Mac's own sound. Without it the plain one is used.
fn prepare_quiet_mic(mic: &mut Option<crate::echo::QuietMic>, name: &str) {
    if mic.as_ref().is_none_or(|m| !m.fits(name)) {
        *mic = None;
        *mic = crate::echo::QuietMic::new(name)
            .inspect_err(|e| tracing::warn!("The Mac's own sound can't be left out of the microphone: {e:#}"))
            .ok();
    }
}

enum ListenExit {
    Reload(VoiceConfig),
    Muted,
    SwitchDevice,
    Shutdown,
}

/// Always use Windows WASAPI's native `default_input_config()` (e.g. 44.1 kHz or 48 kHz)
/// and resample cleanly with `Resampler16k`. Never override rate/channels on WASAPI shared mode!
fn open_default_input_config(
    device: &cpal::Device,
) -> Result<(cpal::StreamConfig, cpal::SampleFormat)> {
    let def = device.default_input_config()?;
    let fmt = def.sample_format();
    Ok((def.into(), fmt))
}

fn build_resampled_input_stream(
    device: &cpal::Device,
    stream_cfg: &cpal::StreamConfig,
    sample_fmt: cpal::SampleFormat,
    pcm_tx: mpsc::SyncSender<Vec<f32>>,
) -> Result<cpal::Stream> {
    let src_rate = stream_cfg.sample_rate.0;
    let channels = stream_cfg.channels as usize;
    let err_fn = |err| tracing::warn!("cpal audio input error: {err}");

    let stream = match sample_fmt {
        cpal::SampleFormat::F32 => {
            let mut resampler = Resampler16k::new(src_rate, channels);
            device.build_input_stream(
                stream_cfg,
                move |data: &[f32], _| {
                    let mono16 = resampler.push_interleaved(data);
                    if !mono16.is_empty() {
                        let _ = pcm_tx.try_send(mono16);
                    }
                },
                err_fn,
                None,
            )?
        }
        cpal::SampleFormat::I16 => {
            let mut resampler = Resampler16k::new(src_rate, channels);
            device.build_input_stream(
                stream_cfg,
                move |data: &[i16], _| {
                    let f32s: Vec<f32> = data.iter().map(|&s| s as f32 / 32768.0).collect();
                    let mono16 = resampler.push_interleaved(&f32s);
                    if !mono16.is_empty() {
                        let _ = pcm_tx.try_send(mono16);
                    }
                },
                err_fn,
                None,
            )?
        }
        cpal::SampleFormat::U16 => {
            let mut resampler = Resampler16k::new(src_rate, channels);
            device.build_input_stream(
                stream_cfg,
                move |data: &[u16], _| {
                    let f32s: Vec<f32> = data
                        .iter()
                        .map(|&s| (s as f32 - 32768.0) / 32768.0)
                        .collect();
                    let mono16 = resampler.push_interleaved(&f32s);
                    if !mono16.is_empty() {
                        let _ = pcm_tx.try_send(mono16);
                    }
                },
                err_fn,
                None,
            )?
        }
        other => return Err(anyhow!("unsupported mic sample format {:?}", other)),
    };
    Ok(stream)
}

/// Keeps the microphone on until it is dropped.
enum OpenMic {
    Shared { _stream: cpal::Stream },
}

/// Starts the microphone as it is, with whatever it hears.
fn start_plain_mic(device: &cpal::Device, dev_name: &str) -> Result<(OpenMic, mpsc::Receiver<Vec<f32>>)> {
    let (stream_cfg, sample_fmt) = open_default_input_config(device)?;
    let src_rate = stream_cfg.sample_rate.0;
    let channels = stream_cfg.channels as usize;

    tracing::info!(
        "Always-listening mic started: {} ({}Hz, {}ch, {:?})",
        dev_name,
        src_rate,
        channels,
        sample_fmt
    );
    // Audio arrives in chunks of about 10 ms and is dropped once this is full. Qwen3 can take seconds
    // to decode a long window on a slow CPU, so keep about 10 s.
    let (pcm_tx, pcm_rx) = mpsc::sync_channel::<Vec<f32>>(1024);
    let stream = build_resampled_input_stream(device, &stream_cfg, sample_fmt, pcm_tx)?;
    stream.play()?;
    Ok((OpenMic::Shared { _stream: stream }, pcm_rx))
}

/// Voiced frames of 32 ms that are speech and not a knock, a cough or the end of an echo.
const SPEECH_FRAMES: usize = 8;

/// Quieter than someone in front of the Mac, louder than people across the room.
const NEAR_RMS: f32 = 0.008;

/// How much of our own voice there may be in the current utterance.
///
/// Loudness alone does not tell the user from us: for a moment what echo cancellation leaves of our
/// voice is as loud as a person. The words do, and the moment they were said. People who talk to
/// each other in the room say other words too, but not as loud as someone in front of the Mac.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct OwnVoice {
    /// It was audible at some point, so the transcript may contain our words.
    overlaps: bool,
    /// It was audible from the start and nothing has shown yet that the user is talking too.
    /// Speech that began in silence is the user's, even when our reply repeats it.
    alone: bool,
    /// Voiced frames before our voice, during it, and after its last echo.
    before: usize,
    during: usize,
    after: usize,
    /// Voiced frames as loud as someone in front of the Mac.
    near: usize,
}

impl OwnVoice {
    /// `audible` says whether our voice could be heard when this frame was recorded.
    fn on_voiced_frame(&mut self, onset: bool, rms: f32, audible: bool) {
        if onset {
            *self = Self { alone: audible, ..Self::default() };
        }
        self.near += usize::from(rms >= NEAR_RMS);
        if audible {
            // A noise just before our first word does not make our words the user's.
            self.alone |= !self.overlaps && self.before < SPEECH_FRAMES;
            self.overlaps = true;
            self.during += 1;
            self.after = 0;
        } else if self.overlaps {
            self.after += 1;
        } else {
            self.before += 1;
        }
    }

    /// A rustle too short and faint to be speech. The speech model writes a "Ciao" or a "Grazie" for
    /// it all the same.
    fn is_noise(&self) -> bool {
        self.near == 0 && self.before + self.during + self.after < SPEECH_FRAMES
    }

    /// Returns whether the user said stop, alone or right after our own words. Silences our voice
    /// then, and also when the words are clearly not ours.
    fn on_transcript(&mut self, heard: &str, stops: fn(&str) -> bool, guard: &SpeechFeedbackGuard) -> bool {
        // Half of a word of ours can look like a stop: "annulla" of "il compito è stato annullato".
        let ours = self.alone && self.near < SPEECH_FRAMES && guard.cut_short(heard);
        let after_us = if self.overlaps { guard.after_own_words(heard) } else { String::new() };
        let stop = !ours && (stops(heard) || self.overlaps && stops(&after_us));
        let users = if self.alone {
            self.near >= SPEECH_FRAMES && heard.split_whitespace().count() >= 2
                && (is_someone_elses(heard, guard) || italian::command(&after_us).is_some())
        } else {
            !self.is_noise() && !is_filler_noise(heard) && (!self.overlaps || self.near >= CLOSE_FRAMES)
        };
        if stop || users {
            guard.cancel_on_barge_in();
            self.alone = false;
        }
        stop
    }

    /// What the user said in a finished sentence, or `None` when only our own voice or a noise was
    /// heard.
    fn users_words<'a>(&self, heard: &'a str, guard: &SpeechFeedbackGuard) -> Option<&'a str> {
        if self.is_noise() {
            return None;
        }
        if !self.overlaps {
            return Some(heard);
        }
        // Our voice was on, and nobody spoke in front of the Mac.
        if self.near < CLOSE_FRAMES {
            return None;
        }
        // Repeating our words is how people answer: "La mail non mandarla". They are cut only when
        // what is left stands on its own.
        let rest = guard.without_own_start(heard);
        let cut = !rest.is_empty() && rest.len() < heard.len();
        let users = if cut && (italian::begins_request(rest) || italian::is_answer(rest)) { rest } else { heard };
        if !self.alone || self.before >= SPEECH_FRAMES {
            return Some(users);
        }
        // A "no" is over in a quarter of a second, often before the echo of our question.
        if italian::is_answer(heard) && self.during + self.after <= SHORT_ANSWER && guard.own_share(heard) == 0.0 {
            return Some(heard);
        }
        // "Sì, invia" over "Premo Invia?": the question has no yes in it, so somebody answered.
        let first = heard.split(|c: char| !c.is_alphabetic()).find(|word| !word.is_empty()).unwrap_or_default();
        if (matches!(first.to_lowercase().as_str(), "sì" | "si" | "no" | "ok" | "okay" | "certo") || italian::plain(heard).starts_with("va bene ")) && (2..=4).contains(&heard.split_whitespace().count()) && guard.own_share(first) == 0.0 {
            return Some(heard);
        }
        // Other words that nobody can tell from an echo count only if they came after our voice.
        if self.after < CLOSE_FRAMES {
            return None;
        }
        (cut || self.after > self.during || guard.own_share(heard) < OWN_SHARE).then_some(users)
    }
}

/// How many silent frames end a sentence, from what it says so far. A whole command is carried out at
/// once, and who stops at "fammi il riassunto della" is still looking for the word.
fn pause_after(heard: &str, normal: usize) -> usize {
    const COMMAND: usize = 10; // 320 ms
    const QUESTION: usize = 14; // 450 ms
    const UNFINISHED: usize = 40; // 1.3 s
    let words = heard.split_whitespace().count();
    // The name is still being written down: "Apri Blender" has nothing else to wait for.
    if matches!(italian::plain(heard).as_str(), "passa a" | "torna a" | "passa alla modalita") {
        normal
    } else if italian::is_unfinished(heard) {
        normal.max(UNFINISHED)
    // "Vai su" may go on with a name, and a word alone with anything.
    } else if words >= 2 && !italian::ends_open(heard) && italian::command(heard).is_some() {
        normal.min(COMMAND)
    } else if words >= 3 && heard.trim_end().ends_with('?') {
        normal.min(QUESTION)
    } else {
        normal
    }
}

/// Voiced frames of someone in front of the Mac that are enough for a short word.
const CLOSE_FRAMES: usize = 3;
/// The longest "sì, grazie", in voiced frames. An echo that lasts longer is not one.
const SHORT_ANSWER: usize = 25;

/// Too many words that we did not say, even when the user takes up some of ours: "La cartella
/// Fornitori invece quanti ne contiene?"
fn is_someone_elses(heard: &str, guard: &SpeechFeedbackGuard) -> bool {
    let share = guard.own_share(heard);
    share < OWN_SHARE || share < 0.65 && guard.foreign_words(heard) >= 3
}

/// Echo comes back garbled, so less than half of the words is enough to call it ours.
const OWN_SHARE: f32 = 0.4;

/// Tells how late the sound is examined, from when it had to be waited for.
struct SoundClock {
    started: Instant,
    /// Milliseconds between the time and the length of the sound received, when nothing was waiting.
    offset_ms: u64,
}

impl SoundClock {
    fn new() -> Self {
        Self { started: Instant::now(), offset_ms: 0 }
    }

    /// The queue was empty: the sound received so far ends now.
    fn caught_up(&mut self, samples_16k: u64) {
        self.offset_ms = self.elapsed_ms().saturating_sub(samples_16k / 16);
    }

    /// When the sound up to `samples_16k` was recorded.
    fn recorded(&self, samples_16k: u64) -> Instant {
        let end_ms = (self.offset_ms + samples_16k / 16).min(self.elapsed_ms());
        self.started + Duration::from_millis(end_ms)
    }

    fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }
}

/// Runs ONE continuous always-listening mic session across unlimited utterances until muted, device-switched, or shutdown.
#[allow(clippy::too_many_arguments)]
fn run_continuous_listening(
    stt: &mut TranscribeEngine,
    steerer: &mut IncrementalWordSteerer,
    vad: &mut VadEngine,
    hub: &SteeringHub,
    ui: &Arc<RwLock<VoiceUiState>>,
    listening_flag: &Arc<AtomicBool>,
    confirm_intercept: &Arc<AtomicBool>,
    confirm_transcript: &Arc<RwLock<String>>,
    cmd_rx: &mpsc::Receiver<VoiceCmd>,
    selected_device: &mut Option<String>,
    contextual_correction: bool,
    corrector: &ContextSpeechCorrector,
    speaker_verifier: &SpeakerVerifier,
    speech_guard: &SpeechFeedbackGuard,
    sound: Option<&mpsc::Receiver<Vec<f32>>>,
    #[cfg(target_os = "macos")] quiet_mic: &mut Option<crate::echo::QuietMic>,
) -> Result<ListenExit> {
    let device = if sound.is_none() { Some(select_input_device(selected_device.as_deref())?) } else { None };
    let dev_name = device.as_ref().map_or_else(|| "Suono di prova".into(), |d| d.name().unwrap_or_else(|_| "Default Mic".into()));
    let quiet = if device.is_some() {
        prepare_quiet_mic(quiet_mic, &dev_name);
        quiet_mic.as_mut().map(|mic| mic.listen()).transpose()?
    } else {
        None
    };
    let needs_plain = quiet.is_none();
    #[cfg(not(target_os = "macos"))]
    let needs_plain = true;
    let plain = match &device {
        Some(device) if needs_plain => Some(start_plain_mic(device, &dev_name)?),
        _ => None,
    };
    let pcm_rx = sound.or(plain.as_ref().map(|(_, rx)| rx));
    let pcm_rx = quiet.as_ref().map(|mic| mic.audio()).or(pcm_rx);
    let pcm_rx = pcm_rx.ok_or_else(|| anyhow!("no microphone started"))?;
    ui.write().mic_name = dev_name;

    let mut acc: Vec<f32> = Vec::with_capacity(4096);
    // Ephemeral timestamped ring buffer (~1.5s) replays only unconsumed frames across barge-in boundaries
    let mut ring = AudioRingBuffer::new(48);
    let mut utterance_pcm: Vec<f32> = Vec::with_capacity(16_000);
    let session_clock = Instant::now();
    let session = crate::steerer::next_session();
    let mut utterance = session;
    let mut utterance_onset_ms: Option<u64> = None;
    let mut last_voiced_ms: Option<u64> = None;
    let mut session_samples_16k: u64 = 0;
    let mut sound_clock = SoundClock::new();
    let mut speech_epoch = hub.cancel_epoch();
    // The epoch that a stop at the beginning of this sentence started.
    let mut own_stop: Option<u64> = None;
    let mut stream_active = false;
    let mut own_voice = OwnVoice::default();
    let mut last_partial = String::new();
    let mut speech_frames = 0usize;
    let mut quiet_frames = 0usize;
    let mut exit_reason = ListenExit::Muted;
    let silence_limit = vad.silence_limit_frames();
    let fuzzy_names = stt.allows_fuzzy_names();
    let mut missed = 0;
    let mut output_checked = Instant::now();
    let mut began = Instant::now();

    while listening_flag.load(Ordering::SeqCst) {
        let mut switch_now = false;
        while let Ok(c) = cmd_rx.try_recv() {
            match c {
                VoiceCmd::Reload(cfg) => return Ok(ListenExit::Reload(cfg)),
                VoiceCmd::Shutdown => {
                    exit_reason = ListenExit::Shutdown;
                    listening_flag.store(false, Ordering::SeqCst);
                }
                VoiceCmd::StopListening => {
                    exit_reason = ListenExit::Muted;
                    listening_flag.store(false, Ordering::SeqCst);
                }
                VoiceCmd::SetDevice(dev) => {
                    *selected_device = dev;
                    exit_reason = ListenExit::SwitchDevice;
                    switch_now = true;
                }
                VoiceCmd::StartListening => {
                }
            }
        }
        if switch_now || !listening_flag.load(Ordering::SeqCst) {
            break;
        }

        if let Some(mic) = &quiet
            && !stream_active
            && output_checked.elapsed() >= Duration::from_secs(1)
        {
            output_checked = Instant::now();
            if !mic.output_unchanged() {
                exit_reason = ListenExit::SwitchDevice;
                break;
            }
        }

        let waiting = pcm_rx.try_recv();
        let late = waiting.is_ok();
        let chunk = match waiting.or_else(|_| pcm_rx.recv_timeout(Duration::from_millis(35))) {
            Ok(c) => {
                missed = 0;
                if !late {
                    sound_clock.caught_up(session_samples_16k + (acc.len() + c.len()) as u64);
                }
                c
            }
            // Sound arrives even in a silent room, so a long gap means the microphone is gone.
            Err(mpsc::RecvTimeoutError::Timeout) if missed >= 100 => {
                return Err(anyhow!("the microphone stopped sending sound"));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                missed += 1;
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };

        acc.extend_from_slice(&chunk);
        while acc.len() >= 512 {
            let frame: Vec<f32> = acc.drain(..512).collect();
            session_samples_16k = session_samples_16k.saturating_add(512);
            let (voiced, rms, _prob, ended) = vad.process(&frame);
            let now_ms = session_clock.elapsed().as_millis() as u64;
            if voiced {
                last_voiced_ms = Some(now_ms);
            }
            let frame_seq = ring.push(now_ms, rms, voiced, frame.clone());

            {
                let mut st = ui.write();
                st.rms_level = rms;
                st.waveform.rotate_left(1);
                st.waveform[15] = (rms * 32.0).clamp(0.06, 1.0);
            }

            if voiced {
                let audible = speech_guard.was_audible(sound_clock.recorded(session_samples_16k));
                own_voice.on_voiced_frame(!stream_active, rms, audible);
            }

            if !stream_active {
                if voiced {
                    stt.begin_stream()?;
                    stream_active = true;
                    began = sound_clock.recorded(session_samples_16k);
                    utterance = crate::steerer::next_session();
                    utterance_onset_ms = Some(now_ms);
                    last_voiced_ms = Some(now_ms);
                    utterance_pcm.clear();
                    speech_epoch = hub.cancel_epoch();
                    own_stop = None;
                    steerer.reset();
                    last_partial.clear();
                    speech_frames = 0;
                    quiet_frames = 0;

                    // Replay ONLY unconsumed ring frames (up to 14 frames / ~448ms) so opening
                    // interruption syllables ("no, Ahmed") are never clipped or double-fed!
                    let lead = ring.take_unconsumed_pcm(14);
                    if !lead.is_empty() {
                        if utterance_pcm.len() < 48_000 {
                            utterance_pcm.extend_from_slice(&lead);
                        }
                        let _ = stt.feed_voiced(&lead, true);
                        // Current frame was included in `lead`, skip feeding it twice!
                        speech_frames += 1;
                        quiet_frames = 0;
                        continue;
                    }
                } else {
                    continue;
                }
            }

            speech_frames += 1;
            if voiced {
                quiet_frames = 0;
            } else {
                quiet_frames += 1;
            }
            ring.mark_consumed(frame_seq);
            if voiced && utterance_pcm.len() < 48_000 {
                utterance_pcm.extend_from_slice(&frame);
            }

            // Feed clean un-distorted 16kHz PCM directly to local STT (Moonshine's CMVN frontend
            // and Nemotron's log-mel frontend handle low-RMS mics cleanly without pumping AGC).
            if let Ok(text) = stt.feed_voiced(&frame, voiced) {
                // D4.1 §2: Preserve trailing decoder boundary information BEFORE trimming!
                let had_trailing_ws = text.ends_with(char::is_whitespace);
                let trimmed = text.trim();
                if !trimmed.is_empty() && trimmed != last_partial {
                    last_partial = trimmed.to_string();
                    let confirming = confirm_intercept.load(Ordering::Relaxed);
                    // The card takes "no" and "cancel" as an answer, but it does not know the Italian stops.
                    let stops = if confirming { is_italian_stop } else { is_immediate_stop };
                    let stop = own_voice.on_transcript(&last_partial, stops, speech_guard);
                    if !own_voice.alone { ui.write().partial_transcript = last_partial.clone(); }
                    let blocked = confirming || stop || own_voice.alone
                        || speech_epoch != hub.cancel_epoch();
                    let steering = !blocked;

                    // While the confirmation card is waiting for a spoken Yes/No, route speech
                    // exclusively to the confirm prompt without launching a separate agent task.
                    // Our own voice must never answer it.
                    if confirming && !own_voice.alone {
                        *confirm_transcript.write() = last_partial.clone();
                    }
                    if stop {
                        {
                            tracing::info!("Voice cancel keyword detected: {:?}", last_partial);
                            let before = hub.cancel_epoch();
                            hub.request_cancel();
                            // A stop from the keyboard or the mouse in between silences the sentence.
                            own_stop = (before == speech_epoch || own_stop == Some(before)).then_some(before + 1);
                        }
                    } else if steering {
                        let corrected_out = if contextual_correction {
                            corrector.correct_with(&last_partial, fuzzy_names)
                        } else {
                            crate::corrector::CorrectionOutcome {
                                raw_transcript: last_partial.clone(),
                                corrected: last_partial.clone(),
                                applied_replacements: Vec::new(),
                            }
                        };
                        let steerer_input = if had_trailing_ws
                            && !corrected_out.corrected.ends_with(char::is_whitespace)
                        {
                            format!("{} ", corrected_out.corrected)
                        } else {
                            corrected_out.corrected.clone()
                        };
                        loop {
                            // Keep the whole completed phrase when deciding whether
                            // an active task should be interrupted. A three-word
                            // prefix can lose the action in "and then please open…".
                            let (decision, signal) = steerer.on_partial_adaptive(
                                &steerer_input, false,
                            );
                            match decision {
                                SteerDecision::Stop { .. } => {
                                    speech_guard.cancel_on_barge_in();
                                    hub.request_cancel();
                                    break;
                                }
                                SteerDecision::Hold { raw } => {
                                    hub.set_paused(true);
                                    let mut ev = SteerEvent::voice_partial(raw.clone(), raw, 1)
                                        .in_session(session)
                                        .in_utterance(utterance)
                                        .with_revision(steerer.revision())
                                        .with_intent_generation(hub.intent_generation())
                                        .with_audio_sample_offset(session_samples_16k)
                                        .with_signal(SteerSignal::Hold)
                                        .with_raw_transcript(corrected_out.raw_transcript.clone());
                                    if let Some(onset) = utterance_onset_ms {
                                        ev = ev.with_speech_onset_ms(onset);
                                    }
                                    if let Some(lv) = last_voiced_ms {
                                        ev = ev.with_last_voiced_ms(lv);
                                    }
                                    hub.send(ev);
                                    break;
                                }
                                SteerDecision::PrepareSession { raw } => {
                                    let mut ev = SteerEvent::prepare_session(raw)
                                        .in_session(session)
                                        .in_utterance(utterance)
                                        .with_audio_sample_offset(session_samples_16k);
                                    if let Some(onset) = utterance_onset_ms {
                                        ev = ev.with_speech_onset_ms(onset);
                                    }
                                    hub.send(ev);
                                    break;
                                }
                                SteerDecision::EmitPartial {
                                    full,
                                    delta,
                                    word_count,
                                    ..
                                } => {
                                    // A stride can cut a valid longer hypothesis down to
                                    // just the name and an unstable word. Re-evaluate the
                                    // actual dispatched text before the planner sees it.
                                    tracing::info!(
                                        "Voice steer ({} words, {:?}, rev={}): full={:?} delta={:?}",
                                        word_count,
                                        signal,
                                        steerer.revision(),
                                        full,
                                        delta
                                    );
                                    let mut ev = SteerEvent::voice_partial(full, delta, word_count)
                                        .in_session(session)
                                        .in_utterance(utterance)
                                        .with_revision(steerer.revision())
                                        .with_intent_generation(hub.intent_generation())
                                        .with_prefix_tail(
                                            steerer.stable_prefix(),
                                            steerer.provisional_tail(),
                                        )
                                        .with_audio_sample_offset(session_samples_16k)
                                        .with_signal(signal)
                                        .with_raw_transcript(corrected_out.raw_transcript.clone());
                                    if let Some(onset) = utterance_onset_ms {
                                        ev = ev.with_speech_onset_ms(onset);
                                    }
                                    if let Some(lv) = last_voiced_ms {
                                        ev = ev.with_last_voiced_ms(lv);
                                    }
                                    hub.send(ev);
                                }
                                SteerDecision::None | SteerDecision::Finalize { .. } => break,
                            }
                        }
                    }
                }
            }

            // Wall-clock gaps between recognizer updates are not pauses. On a
            // loaded CPU, several voiced frames can share the same transcript.
            // Thirteen consecutive silent 32 ms frames. Keep the configured
            // pause for dictation, incomplete commands and in-flight changes.
            // Still run the normal speaker, audience, echo and epoch checks.
            let navigation_done = false;
            let vad_done = {
                let _ = navigation_done;
                let known = stt.decoded_through_pause() && !confirm_intercept.load(Ordering::Relaxed);
                let limit = if known { pause_after(&last_partial, silence_limit) } else { silence_limit };
                quiet_frames >= limit || ended && limit <= silence_limit
            };
            let max_len = speech_frames >= 900;
            if vad_done || max_len {
                let final_text = stt.finalize().unwrap_or_else(|_| last_partial.clone());
                let chosen_raw = if final_text.trim().is_empty() {
                    last_partial.trim().to_string()
                } else {
                    final_text.trim().to_string()
                };

                // A task can end while the final decode is still running.
                // An aside heard during that task must not become a new goal.
                let in_audience = |_: &str| true;

                ui.write().heard_from = Some(began);
                let confirming = confirm_intercept.load(Ordering::Relaxed);
                let stops = if confirming { is_italian_stop } else { is_cancel_command };
                let stop = own_voice.on_transcript(&chosen_raw, stops, speech_guard);

                let chosen_raw = match own_voice.users_words(&chosen_raw, speech_guard) {
                    Some(words) if words.len() < chosen_raw.len() => words.to_string(),
                    Some(_) => chosen_raw,
                    None if stop => chosen_raw,
                    None => {
                        tracing::debug!("Ignored our own voice or a noise: {chosen_raw:?} {own_voice:?}");
                        String::new()
                    }
                };
                if chosen_raw.is_empty() {
                    ui.write().partial_transcript.clear();
                } else if confirming {
                    if stop {
                        hub.request_cancel();
                    }
                    if !chosen_raw.is_empty() {
                        // The line break says that the sentence is over.
                        *confirm_transcript.write() = format!("{chosen_raw}\n");
                        let mut st = ui.write();
                        st.last_heard = chosen_raw;
                        st.partial_transcript.clear();
                    } else {
                        ui.write().partial_transcript.clear();
                    }
                } else if !chosen_raw.is_empty() && !is_filler_noise(&chosen_raw) && in_audience(&chosen_raw) {
                    let is_stop = stop;
                    let spk = speaker_verifier.verify(&utterance_pcm, is_stop);
                    let corr = if contextual_correction {
                        corrector.correct_with(&chosen_raw, fuzzy_names)
                    } else {
                        crate::corrector::CorrectionOutcome {
                            raw_transcript: chosen_raw.clone(),
                            corrected: chosen_raw.clone(),
                            applied_replacements: Vec::new(),
                        }
                    };
                    let chosen = corr.corrected;
                    {
                        tracing::info!(
                            "Voice utterance finalized: {:?} (speaker={:?}, {:?})",
                            chosen,
                            spk,
                            own_voice
                        );
                        let mut st = ui.write();
                        st.last_heard = chosen.clone();
                        st.partial_transcript.clear();
                    }
                    if is_stop {
                        hub.request_cancel();
                    } else if !spk.should_accept_for_capture() {
                        tracing::debug!("Ignored utterance (speaker={:?})", spk);
                    } else if let Some(commands) = buadive_core::app_command::parse(&chosen_raw)
                        .filter(|_| !steerer.has_started())
                    {
                        // Before the check for a cancel, because "Stop" may be heard before "listening".
                        tracing::info!("App commands: {commands:?}");
                        hub.send_app_commands(&commands);
                    } else if speech_epoch != hub.cancel_epoch() && !still_asks(&chosen, own_stop, hub.cancel_epoch()) {
                        // Stop must also suppress a late confirmation after cancellation.
                    } else if let Some(fin) = steerer.finalize_utterance(&chosen) {
                        let mut ev = final_event(fin)
                            .in_session(session)
                            .in_utterance(utterance)
                            .with_intent_generation(hub.intent_generation())
                            .with_audio_sample_offset(session_samples_16k)
                            .with_raw_transcript(corr.raw_transcript);
                        if let Some(onset) = utterance_onset_ms {
                            ev = ev.with_speech_onset_ms(onset);
                        }
                        if let Some(lv) = last_voiced_ms {
                            ev = ev.with_last_voiced_ms(lv);
                        }
                        hub.send(ev);
                    }
                } else {
                    ui.write().partial_transcript.clear();
                }

                // Reset ONLY this utterance and STAY ALWAYS LISTENING!
                stt.reset();
                steerer.reset();
                vad.reset_utterance();
                utterance_pcm.clear();
                utterance_onset_ms = None;
                last_voiced_ms = None;
                last_partial.clear();
                stream_active = false;
                speech_frames = 0;
                quiet_frames = 0;
            }
        }
    }

    Ok(exit_reason)
}

/// "Ferma" stops the work the moment it is heard. When the sentence turns out to be "ferma la
/// musica", it is a request, unless something else has stopped the assistant since.
fn still_asks(sentence: &str, own_stop: Option<u64>, now: u64) -> bool {
    own_stop == Some(now) && asks_after_a_stop(sentence)
}

#[test]
fn a_stop_that_goes_on_is_heard_to_the_end() {
    assert!(still_asks("Ferma la musica", Some(4), 4));
    assert!(!still_asks("Ferma la musica", Some(4), 5), "stopped again with the keyboard");
    assert!(!still_asks("Ferma la musica", None, 4), "stopped by something else");
    assert!(!still_asks("Fermati, hai sbagliato pulsante", Some(4), 4));
}

// Preserve the revision allocated before reset. An unchanged partial needs
// one explicit end, so pending work can finish without scheduling it again.
fn final_event(fin: crate::steerer::FinalizedSpeech) -> SteerEvent {
    if fin.text_changed {
        let sig = classify_speech_signal(&fin.full);
        SteerEvent::voice_final(fin.full, fin.word_count)
            .with_revision(fin.revision)
            .with_signal(sig)
    } else {
        SteerEvent::utterance_end(fin.full, fin.word_count, fin.revision)
    }
}

use self::is_cancel_command as is_immediate_stop;

fn is_cancel_command(text: &str) -> bool {
    if is_italian_stop(text) {
        return true;
    }
    let clean: String = text
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .trim()
        .to_ascii_lowercase();
    // Translated Hold signals retain their existing steering semantics.
    let clean = buadive_core::russian::command(&clean)
        .or_else(|| buadive_core::arabic::command(&clean))
        .or_else(|| buadive_core::indonesian::command(text).map(Into::into))
        .or_else(|| buadive_core::romanian::command(text))
        .unwrap_or(clean);
    let mut command = clean.as_str();
    let prefixes = ["okay ", "ok ", "hey ", "no ", "wait ", "please ", "just "].into_iter();
    while let Some(rest) = prefixes.clone().find_map(|p| command.strip_prefix(p)) {
        command = rest.trim_start();
    }
    let command = command.strip_suffix(" please").unwrap_or(command);
    matches!(command, "stop" | "cancel" | "abort" | "stop now" | "cancel that" | "stop it" | "stop that" | "stop this"
        | "stop stop" | "stop stop stop" | "stop drawing" | "stop typing" | "stop clicking" | "cancel it" | "cancel this")
}

#[test]
fn natural_stop_phrases_cancel_but_other_uses_of_stop_do_not() {
    for text in ["Stop.", "Okay, stop.", "No, wait, stop it!", "Stop please", "stop drawing"] {
        assert!(is_cancel_command(text), "{text}");
    }
    for text in ["Hey Skydive, stop!", "Wait!", "Never mind.", "Don't do that", "Stop everything"] {
        assert_eq!(is_cancel_command(text), false, "{text}");
    }
    for text in ["Stop the music", "Don't stop", "Open the bus stop page", "Okay"] {
        assert!(!is_cancel_command(text), "{text}");
    }
}

#[test]
fn italian_stop_words_cancel_but_requests_that_contain_them_do_not() {
    for text in ["Fermati.", "Basta così!", "Aspetta un attimo", "Annulla", "Ok, fermati subito."] {
        assert!(is_cancel_command(text) && is_immediate_stop(text), "{text}");
    }
    // A live transcript that so far is only "Annulla" stops at once, exactly like "Cancel".
    for (word, request) in [("Annulla", "Annulla l'ordine 45"), ("Cancel", "Cancel order 45")] {
        assert!(is_immediate_stop(word), "{word}");
        assert!(!is_immediate_stop(request) && !is_cancel_command(request), "{request}");
    }
    assert!(!is_cancel_command("Aspetta che si carichi e poi clicca"));
}

#[cfg(test)]
mod own_voice_tests {
    use super::*;
    use crate::speech_out::test_voice::TestVoice;

    const REPLY: &str = "Ordine QX-7140 in consegna a Via S. Pietro 45, perché è già partito.";

    /// Frames of speech in front of the Mac, recorded while our voice was audible or not.
    fn hear(own: &mut OwnVoice, first: bool, frames: usize, audible: bool) {
        hear_at(own, NEAR_RMS * 2.0, first, frames, audible);
    }

    fn hear_at(own: &mut OwnVoice, rms: f32, first: bool, frames: usize, audible: bool) {
        for frame in 0..frames {
            own.on_voiced_frame(first && frame == 0, rms, audible);
        }
    }

    #[test]
    fn people_across_the_room_neither_silence_us_nor_ask_for_anything() {
        let voice = TestVoice::speaking(REPLY);
        let mut own = OwnVoice::default();
        hear_at(&mut own, NEAR_RMS / 2.0, true, 60, true);
        hear_at(&mut own, NEAR_RMS / 2.0, false, 60, false);
        let heard = "Hai tutti i documenti, bastano quelli, serve anche qualcos'altro?";
        assert!(!own.on_transcript(heard, is_immediate_stop, &voice.guard));
        assert_eq!((voice.stops(), own.users_words(heard, &voice.guard)), (0, None));
        assert!(own.on_transcript("Fermati", is_immediate_stop, &voice.guard), "a stop counts from anywhere");
    }

    #[test]
    fn our_own_echo_neither_silences_us_nor_becomes_a_request() {
        let voice = TestVoice::speaking(REPLY);
        let mut own = OwnVoice::default();
        hear(&mut own, true, 60, true);
        for heard in ["Or", "Ordine", "Ordine cu", "Ordine cuics settemila in conse", "Ordine cuics settemila in consegna a via san"] {
            assert!(!own.on_transcript(heard, is_immediate_stop, &voice.guard), "{heard}");
            assert!(own.alone, "{heard}");
        }
        assert_eq!(voice.stops(), 0);
        // The final transcript comes long after the sound and its echo have ended.
        voice.finish();
        for heard in ["Ordine cuics settemila in consegna a via san Pietro 45 perche e gia partito", "Ordine.", "Sì.", "Eh"] {
            assert_eq!(own.users_words(heard, &voice.guard), None, "{heard}");
        }
    }

    /// A knock starts a sentence that then contains only our own voice.
    #[test]
    fn a_noise_before_our_voice_does_not_make_our_words_the_users() {
        let voice = TestVoice::silent();
        let mut own = OwnVoice::default();
        hear(&mut own, true, 3, false);
        voice.speak(REPLY);
        hear(&mut own, false, 40, true);
        assert!(!own.on_transcript("Ordine cuics settemila in consegna", is_immediate_stop, &voice.guard));
        assert_eq!(voice.stops(), 0);
        assert_eq!(own.users_words("Ordine cuics settemila in consegna", &voice.guard), None);
    }

    #[test]
    fn a_rustle_that_is_written_down_as_a_word_is_not_a_request() {
        for (rms, frames, heard, users) in [
            (NEAR_RMS / 8.0, 1, "Ciao.", None),
            (NEAR_RMS / 8.0, 5, "Grazie.", None),
            (NEAR_RMS * 2.0, 5, "Sì.", Some("Sì.")),
            (NEAR_RMS / 2.0, 20, "Apri la posta.", Some("Apri la posta.")),
        ] {
            let voice = TestVoice::silent();
            let mut own = OwnVoice::default();
            hear_at(&mut own, rms, true, frames, false);
            own.on_transcript(heard, is_immediate_stop, &voice.guard);
            assert_eq!(voice.stops(), u64::from(users.is_some()), "{heard}");
            assert_eq!(own.users_words(heard, &voice.guard), users, "{heard}");
        }
    }

    #[test]
    fn a_stop_cuts_through_our_voice() {
        for heard in ["Fermati", "Basta così", "ordine in consegna fermati", "Stop", "Aspetta"] {
            let voice = TestVoice::speaking(REPLY);
            let mut own = OwnVoice::default();
            hear(&mut own, true, 1, true);
            assert!(own.on_transcript(heard, is_immediate_stop, &voice.guard), "{heard}");
            assert_eq!(voice.stops(), 1, "{heard}");
        }
    }

    #[test]
    fn a_stop_after_our_echo_still_stops_the_task() {
        let voice = TestVoice::speaking(REPLY);
        let mut own = OwnVoice::default();
        hear(&mut own, true, 30, true);
        assert!(!own.on_transcript("ordine in consegna", is_immediate_stop, &voice.guard));
        assert!(own.on_transcript("ordine in consegna fermati", is_immediate_stop, &voice.guard));
        assert_eq!(voice.stops(), 1);
    }

    #[test]
    fn words_that_are_not_ours_silence_us_and_are_the_request() {
        let voice = TestVoice::speaking(REPLY);
        let mut own = OwnVoice::default();
        hear(&mut own, true, 40, true);
        assert!(!own.on_transcript("apri", is_immediate_stop, &voice.guard));
        assert_eq!(voice.stops(), 0, "one word may be an echo");
        assert!(!own.on_transcript("apri la posta", is_immediate_stop, &voice.guard));
        assert_eq!(voice.stops(), 1);
        assert_eq!(own.users_words("Apri la posta di oggi", &voice.guard), Some("Apri la posta di oggi"));
        let mixed = "Ordine in consegna apri la posta e leggi il primo messaggio";
        assert_eq!(own.users_words(mixed, &voice.guard), Some("apri la posta e leggi il primo messaggio"));
    }

    #[test]
    fn an_answer_that_begins_on_our_last_word_counts() {
        let voice = TestVoice::speaking("Quale vuoi aprire, Safari o Chrome?");
        for (during, after, heard, users) in [
            (4, 15, "Safari", Some("Safari")),
            (4, 15, "Sì, grazie.", Some("Sì, grazie.")),
            (40, 15, "Safari o Chrome, Chrome", Some("Safari o Chrome, Chrome")),
            (40, 15, "Safari o Chrome, apri Chrome", Some("apri Chrome")),
            (40, 15, "Quale vuoi aprire Safari", None),
            (40, 2, "Sì", None),
            (40, 2, "Sì, invia.", Some("Sì, invia.")),
            (40, 2, "Safari, sì", None),
            (40, 2, "Va bene, mandalo.", Some("Va bene, mandalo.")),
        ] {
            let mut own = OwnVoice::default();
            hear(&mut own, true, during, true);
            hear(&mut own, false, after, false);
            assert_eq!(own.users_words(heard, &voice.guard), users, "{heard} {during} {after}");
        }
    }

    #[test]
    fn the_pause_that_ends_a_sentence_depends_on_what_it_says() {
        for (heard, frames) in [
            ("Aprimi WhatsApp.", 10), ("Apri la chat con papà.", 10), ("Scorri giù", 10), ("Che ore sono?", 14),
            ("Vai su", 18), ("Indietro", 18), ("Scrivi a papà che arrivo tardi.", 18), ("Sì.", 18), ("", 18),
            ("Fammi il riassunto della", 40), ("Aprimi", 40), ("Voglio che", 40),
        ] {
            assert_eq!(pause_after(heard, 18), frames, "{heard}");
        }
    }

    /// Found by an independent review: these answers came out cut, or did not come out at all.
    #[test]
    fn answers_that_take_up_our_words_arrive_whole() {
        for (ours, heard) in [
            ("La mail non è ancora partita. Vuoi che la mandi adesso?", "La mail non mandarla, salvala nelle bozze."),
            ("Il file non è stato cancellato. Lo elimino adesso?", "Il file non cancellarlo, spostalo sulla scrivania."),
            ("Apro la cartella Clienti o la cartella Fornitori?", "La cartella Fornitori, grazie."),
            ("Preferisci lunedì mattina o martedì pomeriggio?", "Martedì pomeriggio alle quattro."),
        ] {
            let voice = TestVoice::speaking(ours);
            for (during, after) in [(6, 30), (0, 36)] {
                let mut own = OwnVoice::default();
                hear(&mut own, true, during, true);
                hear(&mut own, during == 0, after, false);
                assert_eq!(own.users_words(heard, &voice.guard), Some(heard), "{heard} {during}");
            }
        }
    }

    #[test]
    fn a_yes_or_a_no_right_after_a_question_counts() {
        let voice = TestVoice::speaking("Vuoi che la mandi adesso?");
        for (during, after) in [(6, 0), (3, 3), (0, 6), (8, 2)] {
            for heard in ["Sì.", "No.", "No, grazie."] {
                let mut own = OwnVoice::default();
                hear(&mut own, true, during, true);
                hear(&mut own, during == 0, after, false);
                assert_eq!(own.users_words(heard, &voice.guard), Some(heard), "{heard} {during} {after}");
            }
        }
        let mut far = OwnVoice::default();
        hear_at(&mut far, NEAR_RMS / 2.0, true, 10, true);
        assert_eq!(far.users_words("No.", &voice.guard), None, "someone across the room");
    }

    #[test]
    fn who_interrupts_on_the_same_subject_is_heard() {
        for heard in ["La cartella fornitori invece quanti ne contiene?", "La cartella apri Safari"] {
            let voice = TestVoice::speaking("La cartella Clienti contiene 48 documenti.");
            let mut own = OwnVoice::default();
            hear(&mut own, true, 40, true);
            own.on_transcript(heard, is_immediate_stop, &voice.guard);
            assert_eq!(voice.stops(), 1, "{heard}");
        }
    }

    #[test]
    fn a_murmur_before_our_voice_does_not_stop_it() {
        let voice = TestVoice::silent();
        let mut own = OwnVoice::default();
        hear_at(&mut own, NEAR_RMS / 2.0, true, 12, false);
        voice.speak(REPLY);
        hear_at(&mut own, NEAR_RMS / 2.0, false, 40, true);
        own.on_transcript("poi domani andiamo al mare", is_immediate_stop, &voice.guard);
        assert_eq!((voice.stops(), own.users_words("poi domani andiamo al mare", &voice.guard)), (0, None));
    }

    #[test]
    fn half_of_our_own_word_is_not_a_stop() {
        let voice = TestVoice::speaking("Il compito è stato annullato.");
        let mut own = OwnVoice::default();
        hear_at(&mut own, NEAR_RMS / 2.0, true, 30, true);
        assert!(!own.on_transcript("il compito è stato annulla", is_cancel_command, &voice.guard));
        assert!(own.on_transcript("fermati", is_cancel_command, &voice.guard));
    }

    #[test]
    fn a_request_that_our_reply_repeats_still_counts() {
        let voice = TestVoice::silent();
        let mut own = OwnVoice::default();
        hear(&mut own, true, 30, false);
        assert!(!own.on_transcript("modalità ultron", is_cancel_command, &voice.guard));
        voice.speak("Modalità Ultron attiva.");
        hear(&mut own, false, 5, true);
        assert!(own.overlaps && !own.alone);
        assert_eq!(own.users_words("modalità ultron", &voice.guard), Some("modalità ultron"));
        assert!(own.on_transcript("modalità ultron attiva fermati", is_cancel_command, &voice.guard));
    }

    #[test]
    fn words_before_our_voice_starts_drop_the_reply_being_prepared_and_a_noise_does_not() {
        let voice = TestVoice::silent();
        let mut own = OwnVoice::default();
        hear(&mut own, true, 20, false);
        assert_eq!(voice.stops(), 0);
        own.on_transcript("Uh", is_immediate_stop, &voice.guard);
        assert_eq!(voice.stops(), 0);
        own.on_transcript("Uh apri la posta", is_immediate_stop, &voice.guard);
        assert_eq!(voice.stops(), 1);
    }

    #[test]
    fn sound_that_waited_is_dated_when_it_was_recorded() {
        let mut clock = SoundClock::new();
        clock.started = Instant::now() - Duration::from_secs(10);
        // 9 s of sound received with nothing waiting: the device started 1 s after the clock.
        clock.caught_up(9 * 16_000);
        let lag = |samples| clock.started.elapsed().saturating_sub(clock.recorded(samples) - clock.started).as_millis();
        assert!(lag(9 * 16_000) < 50, "{}", lag(9 * 16_000));
        assert!((1000..1050).contains(&lag(8 * 16_000)), "{}", lag(8 * 16_000));
        assert!(lag(20 * 16_000) < 50, "never in the future");
    }
}

#[test]
fn indonesian_stop_words_cancel_but_requests_that_contain_them_do_not() {
    for text in ["Berhenti.", "Berhenti, berhenti!", "Oke, stop dulu.", "Tolong hentikan", "Batal."] {
        assert!(is_cancel_command(text), "{text}");
    }
    for text in ["Jangan berhenti", "Jangan tutup jendela", "Batalkan", "Batalkan pesanan ini", "Berhenti berlangganan", "Tunggu"] {
        assert!(!is_cancel_command(text), "{text}");
    }
}

#[test]
fn romanian_stop_words_cancel_but_requests_that_contain_them_do_not() {
    for text in ["Oprește.", "Oprește-te!", "Opreste", "Gata, oprește-te, te rog.", "Ajunge!", "Anulare"] {
        assert!(is_cancel_command(text), "{text}");
    }
    for text in ["Nu te opri", "Oprește muzica", "Anulează", "Anulează comanda", "Așteaptă", "Nu închide fereastra"] {
        assert!(!is_cancel_command(text), "{text}");
    }
}

#[cfg(test)]
fn same_transcript(a: &str, b: &str) -> bool {
    let normalized = |s: &str| s.trim().trim_end_matches(['.', '?', '!', ',']).to_lowercase();
    normalized(a) == normalized(b)
}

#[test]
fn confirmation_and_stray_speech_do_not_redirect_a_command() {
    assert!(same_transcript("Like this video.", "like this video"));
    assert!(!same_transcript("play this video", "pause this video"));
    assert!(is_filler_noise("I."));
    assert!(is_filler_noise("Uh, can you"));
    assert!(is_filler_noise("And you know"));
    assert!(!is_filler_noise("Pause."));
    assert!(!is_filler_noise("Open Google Docs"));
    assert!(is_filler_noise("Ну, эм"));
    assert!(!is_filler_noise("Да."));
    assert!(is_cancel_command("Стоп.") && is_cancel_command("Отмена."));
    // The start of "отмени последнее действие" must not cancel the run.
    assert!(!is_cancel_command("Отмени.") && !is_cancel_command("Отмени последнее действие"));
}

fn is_filler_noise(text: &str) -> bool {
    !crate::steerer::has_actionable_text(text)
}

/// Live diagnostic probe for `buadive test-mic`: opens default WASAPI input, records `duration_ms`,
/// resamples to 16 kHz, and reports device info, sample count, ambient/peak RMS, and Silero neural VAD probabilities.
pub fn probe_microphone(duration_ms: u64) -> Result<String> {
    let cfg = buadive_core::VoiceConfig::default();
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| anyhow!("no default microphone found"))?;
    let dev_name = device.name().unwrap_or_else(|_| "Default Mic".into());
    let (stream_cfg, sample_fmt) = open_default_input_config(&device)?;
    let (pcm_tx, pcm_rx) = mpsc::sync_channel::<Vec<f32>>(256);
    let stream = build_resampled_input_stream(&device, &stream_cfg, sample_fmt, pcm_tx)?;
    stream.play()?;

    let mut vad = VadEngine::load_or_fallback(Path::new(&cfg.vad_model_path), 512, 32);
    let mut acc = Vec::new();
    let mut total_samples = 0usize;
    let mut peak_rms = 0.0f32;
    let mut min_rms = f32::MAX;
    let mut peak_prob = 0.0f32;
    let mut voiced_frames = 0usize;
    let mut total_frames = 0usize;
    let started = Instant::now();
    let target = Duration::from_millis(duration_ms.max(300));

    while started.elapsed() < target {
        if let Ok(chunk) = pcm_rx.recv_timeout(Duration::from_millis(40)) {
            total_samples += chunk.len();
            acc.extend_from_slice(&chunk);
            while acc.len() >= 512 {
                let frame: Vec<f32> = acc.drain(..512).collect();
                let (voiced, rms, prob, _) = vad.process(&frame);
                peak_rms = peak_rms.max(rms);
                min_rms = min_rms.min(rms);
                peak_prob = peak_prob.max(prob);
                if voiced {
                    voiced_frames += 1;
                }
                total_frames += 1;
            }
        }
    }
    drop(stream);

    Ok(format!(
        "Device: {} | Native: {}Hz {}ch {:?} | VAD: {} | 16kHz samples: {} ({} frames) | min_rms={:.5} peak_rms={:.5} | peak_speech_prob={:.3} | voiced_frames={}/{}",
        dev_name,
        stream_cfg.sample_rate.0,
        stream_cfg.channels,
        sample_fmt,
        vad.label(),
        total_samples,
        total_frames,
        if min_rms == f32::MAX { 0.0 } else { min_rms },
        peak_rms,
        peak_prob,
        voiced_frames,
        total_frames
    ))
}
