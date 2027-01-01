use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio::process::Command;

/// The environment for Claude Code: no keys of other services, and a PATH that finds `node`. Without an
/// Anthropic key left in the shell, it uses the account the user signed in with and not a paid key by surprise.
pub fn clean_provider_env() -> HashMap<String, String> {
    let mut env: HashMap<String, String> = std::env::vars()
        .filter(|(k, _)| {
            let u = k.to_ascii_uppercase();
            !(u == "SSH_CONNECTION"
                || u == "BROWSER"
                // The voice is spoken by this app, and a tool could print the key.
                || u == "FISH_AUDIO_API_KEY"
                || u == "GEMINI_API_KEY"
                || u == "GOOGLE_API_KEY"
                || u == "ANTHROPIC_API_KEY"
                || u == "ANTHROPIC_AUTH_TOKEN"
                || u == "ELECTRON_RUN_AS_NODE")
        })
        .collect();
    // Apps opened from Finder get a bare PATH, but npm launchers must find `node`.
    if let Ok(path) = std::env::join_paths(search_dirs()) {
        env.insert("PATH".into(), path.to_string_lossy().into_owned());
    }
    env.insert("NO_COLOR".into(), "1".into());
    env
}

/// A generated UUID selects a private folder for the sign-in of that account.
pub fn account_env(id: Option<uuid::Uuid>) -> anyhow::Result<HashMap<String, String>> {
    let mut env = clean_provider_env();
    let Some(id) = id else { return Ok(env) };
    let dir = buadive_core::paths::app_dir().join("accounts").join(id.to_string());
    std::fs::create_dir_all(&dir)?;
    env.retain(|name, _| !name.eq_ignore_ascii_case("CLAUDE_CODE_OAUTH_TOKEN"));
    env.insert("CLAUDE_CONFIG_DIR".into(), dir.to_string_lossy().into_owned());
    Ok(env)
}

fn usable_candidate(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// `PATH`, then well-known per-user install folders.
fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect()).unwrap_or_default();
    for dir in install_dirs() {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

fn install_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = vec!["/opt/homebrew/bin".into(), "/usr/local/bin".into()];
    let Some(home) = buadive_core::paths::home_dir() else { return dirs };
    dirs.extend([".local/bin", ".bun/bin", ".volta/bin", ".npm-global/bin"].map(|dir| home.join(dir)));
    let nvm = std::fs::read_dir(home.join(".nvm/versions/node"));
    dirs.extend(nvm.into_iter().flatten().flatten().map(|node| node.path().join("bin")));
    dirs
}

pub fn resolve_executable(command: &str) -> Option<PathBuf> {
    search_dirs().into_iter().map(|dir| dir.join(command)).find(|path| usable_candidate(path))
}

pub fn spawn_cli_command(exe: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    cmd
}
