//! Per-user folders.
use std::path::PathBuf;

/// Named in the instructions sent to models.
pub const OS: &str = if cfg!(windows) { "Windows" } else { "macOS" };
pub const TRANSCRIBE_LIB: &str = if cfg!(windows) { "transcribe.dll" } else { "libtranscribe.dylib" };
pub const ONNX_LIB: &str = if cfg!(windows) { "onnxruntime.dll" } else { "libonnxruntime.dylib" };

fn folder(variable: &str) -> Option<PathBuf> {
    std::env::var_os(variable).filter(|v| !v.is_empty()).map(PathBuf::from)
}

pub fn home_dir() -> Option<PathBuf> {
    // On Windows only Git Bash and the like set `HOME`, and not always to the folder of the user.
    folder(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
}

/// Where Ultron keeps the speech model and what it remembers: `~/Library/Application Support/Ultron`,
/// or `%LOCALAPPDATA%\Ultron`, which stays on this PC because the speech model is over a gigabyte.
pub fn app_dir() -> PathBuf {
    let home = || home_dir().unwrap_or_else(std::env::temp_dir);
    if cfg!(windows) {
        folder("LOCALAPPDATA").unwrap_or_else(|| home().join("AppData").join("Local")).join("Ultron")
    } else {
        home_dir().map_or_else(std::env::temp_dir, |home| home.join("Library/Application Support/Ultron"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_stay_in_the_folder_of_the_user() {
        let dir = app_dir();
        assert!(dir.is_absolute() && dir.ends_with("Ultron"), "{}", dir.display());
        assert!(home_dir().is_some_and(|home| dir.starts_with(home)), "{}", dir.display());
    }
}
