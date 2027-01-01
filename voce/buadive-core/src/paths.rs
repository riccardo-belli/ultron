//! Per-user folders.
use std::path::PathBuf;

/// Named in the instructions sent to models.
pub const OS: &str = "macOS";
pub const TRANSCRIBE_LIB: &str = "libtranscribe.dylib";
pub const ONNX_LIB: &str = "libonnxruntime.dylib";

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Where Ultron keeps the speech model and what it remembers.
pub fn app_dir() -> PathBuf {
    home_dir().map_or_else(std::env::temp_dir, |home| home.join("Library/Application Support/Ultron"))
}
