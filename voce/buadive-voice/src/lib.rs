pub mod capture;
pub mod corrector;
#[cfg(target_os = "macos")]
mod echo;
#[cfg(not(target_os = "macos"))]
#[path = "echo_none.rs"]
mod echo;
pub mod ffi;
pub mod quit;
pub mod fish_tts;
mod output;
pub mod samples;
pub mod resampler;
pub mod ring;
pub mod silero;
pub mod speaker;
pub mod speech_out;
pub mod steerer;
pub mod vad;

pub use capture::{list_input_devices, probe_microphone, VoiceEngine, VoiceUiState};
pub use corrector::{ContextSpeechCorrector, CorrectionContext, CorrectionOutcome};
#[cfg(target_os = "macos")]
pub use echo::show_microphone_modes;
pub use ffi::TranscribeEngine;
pub use fish_tts::{
    change_loudness, estimated_usd, is_mp3, pieces, FishClip, FishSpeaker, FishUsageStats, SpeakOutcome, FISH_TTS_ENDPOINT,
    HARD_ITALIAN_SAMPLE,
};
pub use samples::{SampleVoiceInfo, VoiceChoice, sample_voices};
pub use resampler::Resampler16k;
pub use ring::{AudioRingBuffer, TimestampedFrame};
pub use silero::{SileroVad, VadEngine};
pub use speaker::{extract_voice_embedding, SpeakerProfile, SpeakerVerdict, SpeakerVerifier};
pub use speech_out::{asks_after_a_stop, is_italian_stop, SpeechFeedbackGuard};
pub use steerer::{
    classify_dormant_wake, classify_speech_signal, DormantWakeDecision, FinalizedSpeech,
    IncrementalWordSteerer, SteerDecision,
};
pub use vad::SimpleVad;

pub use steerer::next_session;

/// The sound devices of this computer. Always ask here and never `cpal`.
///
/// On Windows `cpal` keeps one COM object for the whole process and lets go of COM when a thread that used
/// it ends. After the last one Windows unloads the library behind that object, and the next call crashes.
pub(crate) fn sound_host() -> cpal::Host {
    #[cfg(windows)]
    {
        static KEPT: std::sync::Once = std::sync::Once::new();
        KEPT.call_once(|| {
            let _ = unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() };
        });
    }
    cpal::default_host()
}
