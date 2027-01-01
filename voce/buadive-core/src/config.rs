//! Settings of the voice. Ultron fills them from the environment and keeps nothing on disk.
use std::path::PathBuf;

/// Free tier of Fish Audio.
pub const FISH_MODEL_FREE: &str = "s3-pro-free";
pub const FISH_MODEL_PRO: &str = "s3-pro";
pub const FISH_MODEL_DRAMA: &str = "drama-3";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReasoningEffort {
    None,
    Low,
    Medium,
    High,
    XHigh,
}

impl ReasoningEffort {
    pub fn as_str(&self) -> &'static str {
        match self {
            ReasoningEffort::None => "none",
            ReasoningEffort::Low => "low",
            ReasoningEffort::Medium => "medium",
            ReasoningEffort::High => "high",
            ReasoningEffort::XHigh => "xhigh",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VoiceFeedbackMode {
    #[default]
    Silent,
    Brief,
    Conversational,
}

#[derive(Debug, Clone)]
pub struct VoiceConfig {
    pub enabled: bool,
    pub always_listening: bool,
    /// `None` uses the microphone chosen in System Settings.
    pub input_device: Option<String>,
    pub transcribe_dll_path: String,
    pub stt_model_path: String,
    /// Pins the source language of Cohere Transcribe 2. Other models ignore it.
    pub cohere_vietnamese: bool,
    /// Writes what Parakeet Ultra hears with Romanian letters.
    pub romanian_speech: bool,
    pub vad_model_path: String,
    /// New words before a command may start while the sentence is still going.
    pub steer_word_stride: usize,
    /// The pause that ends a sentence.
    pub vad_silence_ms: u64,
    pub n_threads: i32,
    pub use_vulkan: bool,
    /// Corrects app names and visible controls, never quoted or dictated text.
    pub contextual_correction: bool,
    /// Stop always bypasses the check on who is speaking.
    pub speaker_filter_enabled: bool,
    pub speaker_threshold: f32,
    pub feedback_mode: VoiceFeedbackMode,
    /// Frees the speech model after this many idle seconds. 0 keeps it in memory.
    pub idle_unload_secs: u64,
}

/// On a Mac speech runs on the GPU and these are few on purpose. On a PC it may have only the processor:
/// half of the logical cores, which are about the real ones.
fn threads() -> i32 {
    if cfg!(windows) {
        std::thread::available_parallelism().map_or(4, |cores| (cores.get() / 2).clamp(4, 8) as i32)
    } else {
        4
    }
}

impl Default for VoiceConfig {
    fn default() -> Self {
        let file = |name: &str| crate::paths::app_dir().join("voce").join(name).to_string_lossy().into_owned();
        Self {
            enabled: true,
            always_listening: false,
            input_device: None,
            transcribe_dll_path: file(crate::paths::TRANSCRIBE_LIB),
            stt_model_path: file("cohere-transcribe-2.0-Q4_K_M.gguf"),
            cohere_vietnamese: false,
            romanian_speech: false,
            vad_model_path: file("silero_vad.onnx"),
            steer_word_stride: 3,
            vad_silence_ms: 600,
            n_threads: threads(),
            use_vulkan: false,
            contextual_correction: true,
            speaker_filter_enabled: false,
            speaker_threshold: 0.72,
            feedback_mode: VoiceFeedbackMode::Silent,
            idle_unload_secs: 300,
        }
    }
}

/// Which Fish Audio voice reads the replies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceProfile {
    #[default]
    Ultron,
    /// The user's own cloned voice.
    Clone,
}

impl VoiceProfile {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ultron => "Ultron",
            Self::Clone => "La mia voce",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub fish_api_key: String,
    pub fish_model: String,
    /// An id of Fish Audio, or `campione:<name>` for a recording in `voice_samples_dir`.
    pub fish_voice_ultron: String,
    pub fish_voice_clone: String,
    /// A folder for each voice made from a recording, `<data>/voci`.
    pub voice_samples_dir: PathBuf,
    pub active_voice_profile: VoiceProfile,
    pub fish_tts_enabled: bool,
    pub voice: VoiceConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            fish_api_key: String::new(),
            fish_model: FISH_MODEL_FREE.to_owned(),
            fish_voice_ultron: String::new(),
            fish_voice_clone: String::new(),
            voice_samples_dir: crate::paths::app_dir().join("voci"),
            active_voice_profile: VoiceProfile::Ultron,
            fish_tts_enabled: true,
            voice: VoiceConfig::default(),
        }
    }
}

impl AppConfig {
    /// The key given here first, then `FISH_AUDIO_API_KEY`.
    pub fn fish_key(&self) -> Option<String> {
        [Some(self.fish_api_key.clone()), std::env::var("FISH_AUDIO_API_KEY").ok()]
            .into_iter().flatten().map(|v| v.trim().to_owned()).find(|v| !v.is_empty())
    }

    /// Only the known ids. Fish Audio bills any other value as `s3-pro`, so a typo must
    /// never reach the wire.
    pub fn fish_model_id(&self) -> &'static str {
        [FISH_MODEL_PRO, FISH_MODEL_DRAMA].into_iter().find(|id| *id == self.fish_model.trim()).unwrap_or(FISH_MODEL_FREE)
    }

    /// The voice chosen for a profile, as the user wrote it. `None` uses the default voice of the model.
    pub fn fish_voice_id(&self, profile: VoiceProfile) -> Option<&str> {
        let id = match profile {
            VoiceProfile::Ultron => &self.fish_voice_ultron,
            VoiceProfile::Clone => &self.fish_voice_clone,
        };
        Some(id.trim()).filter(|id| !id.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_misspelled_fish_model_never_becomes_the_paid_one() {
        let mut cfg = AppConfig::default();
        for (given, sent) in [
            ("s3-pro", FISH_MODEL_PRO), (" s3-pro ", FISH_MODEL_PRO), ("drama-3", FISH_MODEL_DRAMA), ("s3-pro-free", FISH_MODEL_FREE),
            ("s3-pro-fre", FISH_MODEL_FREE), ("", FISH_MODEL_FREE),
        ] {
            cfg.fish_model = given.into();
            assert_eq!(cfg.fish_model_id(), sent, "{given:?}");
        }
    }

    #[test]
    fn an_empty_voice_uses_the_default_one_of_the_model() {
        let cfg = AppConfig { fish_voice_ultron: " abc ".into(), fish_voice_clone: "  ".into(), ..AppConfig::default() };
        assert_eq!(cfg.fish_voice_id(VoiceProfile::Ultron), Some("abc"));
        assert_eq!(cfg.fish_voice_id(VoiceProfile::Clone), None);
    }
}
