pub mod app_command;
pub mod arabic;
pub mod config;
pub mod indonesian;
pub mod italian;
pub mod paths;
pub mod romanian;
pub mod russian;
pub mod steer;

pub use app_command::AppCommand;
pub use config::{
    AppConfig, ReasoningEffort, VoiceConfig, VoiceFeedbackMode, VoiceProfile, FISH_MODEL_DRAMA, FISH_MODEL_FREE, FISH_MODEL_PRO,
};
pub use steer::{ControlPriority, SteerEvent, SteerSignal, SteerSource, SteeringHub};

pub use uuid::Uuid;

/// A short fingerprint for names of files and keys of maps. Not for secrets.
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |hash, &b| (hash ^ b as u64).wrapping_mul(0x100000001b3))
}

/// The English phrase the local matchers know for a Russian, Arabic, Indonesian or Romanian one.
pub fn to_english(raw: &str) -> Option<String> {
    russian::interpret(raw)
        .or_else(|| arabic::interpret(raw))
        .or_else(|| indonesian::command(raw).map(Into::into))
        .or_else(|| romanian::interpret(raw))
}
