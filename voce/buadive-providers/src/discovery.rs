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
        // Windows calls it "Path", and of two names that differ only in case either one could win.
        env.retain(|name, _| !name.eq_ignore_ascii_case("PATH"));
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

#[cfg(not(windows))]
fn usable_candidate(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn has_extension(path: &Path, any: &[&str]) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| any.iter().any(|known| e.eq_ignore_ascii_case(known)))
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

#[cfg(not(windows))]
fn install_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = vec!["/opt/homebrew/bin".into(), "/usr/local/bin".into()];
    let Some(home) = buadive_core::paths::home_dir() else { return dirs };
    dirs.extend([".local/bin", ".bun/bin", ".volta/bin", ".npm-global/bin"].map(|dir| home.join(dir)));
    let nvm = std::fs::read_dir(home.join(".nvm/versions/node"));
    dirs.extend(nvm.into_iter().flatten().flatten().map(|node| node.path().join("bin")));
    dirs
}

/// Where the installer of Claude Code, WinGet, npm, Node, Volta, pnpm, Bun and Scoop put programs. An
/// app started before the installation still has the old PATH, so these are looked at as well.
#[cfg(windows)]
fn install_dirs() -> Vec<PathBuf> {
    let under = |variable: &str, dirs: &[&str]| -> Vec<PathBuf> {
        let base = std::env::var_os(variable).filter(|v| !v.is_empty()).map(PathBuf::from);
        base.into_iter().flat_map(|base| dirs.iter().map(move |dir| base.join(dir)).collect::<Vec<_>>()).collect()
    };
    [
        under("USERPROFILE", &[r".local\bin"]),
        under("LOCALAPPDATA", &[r"Microsoft\WinGet\Links", r"Programs\claude", r"Programs\ClaudeCode"]),
        under("APPDATA", &["npm"]),
        under("ProgramFiles", &["nodejs", r"WinGet\Links"]),
        under("LOCALAPPDATA", &[r"Programs\nodejs", r"Volta\bin", "pnpm"]),
        under("NVM_SYMLINK", &[""]),
        under("USERPROFILE", &[r".bun\bin", r"scoop\shims"]),
    ]
    .concat()
}

#[cfg(not(windows))]
pub fn resolve_executable(command: &str) -> Option<PathBuf> {
    search_dirs().into_iter().map(|dir| dir.join(command)).find(|path| usable_candidate(path))
}

/// A real program first. npm also leaves a `.cmd` launcher, which goes through `cmd.exe` and its
/// own rules for quotes: what it would start is started directly.
#[cfg(windows)]
pub fn resolve_executable(command: &str) -> Option<PathBuf> {
    resolve_in(&search_dirs(), command)
}

#[cfg(any(windows, test))]
fn resolve_in(dirs: &[PathBuf], command: &str) -> Option<PathBuf> {
    // Aliases of Store apps: there `claude.exe` is the chat app and not the command line.
    let dirs: Vec<&PathBuf> = dirs.iter().filter(|dir| !dir.ends_with("WindowsApps")).collect();
    let find = |extension: &str| dirs.iter().map(|dir| dir.join(format!("{command}.{extension}"))).find(|path| path.is_file());
    find("exe").or_else(|| find("cmd").map(|launcher| launched_by(&launcher).unwrap_or(launcher))).or_else(|| find("bat"))
}

/// The program or script that an npm launcher starts: the quoted path that begins with its own folder.
#[cfg(any(windows, test))]
fn launched_by(launcher: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(launcher).ok()?;
    let dir = launcher.parent()?;
    text.split('"').filter_map(|quoted| {
        let inside = quoted.strip_prefix("%dp0%").or_else(|| quoted.strip_prefix("%~dp0"))?;
        let path = inside.split(['\\', '/']).filter(|part| !part.is_empty()).fold(dir.to_path_buf(), |path, part| path.join(part));
        // `%dp0%\node.exe` is only how the launcher looks for Node.
        let node = path.file_stem().is_some_and(|name| name.eq_ignore_ascii_case("node"));
        (!node && has_extension(&path, &["exe", "js", "cjs", "mjs"]) && path.is_file()).then_some(path)
    }).next()
}

pub fn spawn_cli_command(exe: &Path, args: &[&str]) -> Command {
    let mut cmd = if has_extension(exe, &["js", "cjs", "mjs"]) {
        // A script of npm, for versions without a program of their own.
        let node = resolve_executable("node").unwrap_or_else(|| "node".into());
        let mut cmd = Command::new(node);
        cmd.arg(exe);
        cmd
    } else {
        Command::new(exe)
    };
    cmd.args(args);
    #[cfg(windows)]
    {
        // Without this a black window opens in front of the user for every session.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("buadive-discovery-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn file(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn one_path_and_no_keys_reach_claude() {
        let env = clean_provider_env();
        assert_eq!(env.keys().filter(|name| name.eq_ignore_ascii_case("PATH")).count(), 1);
        assert!(!env.keys().any(|name| ["FISH_AUDIO_API_KEY", "GEMINI_API_KEY", "ANTHROPIC_API_KEY"].contains(&&*name.to_ascii_uppercase())));
        assert_eq!(env["NO_COLOR"], "1");
    }

    #[test]
    fn npm_launchers_lead_to_what_they_start() {
        let dir = folder("npm");
        let package = dir.join("node_modules").join("@anthropic-ai").join("claude-code");
        // As npm writes them today, for a program and for a script.
        file(&dir.join("claude.cmd"), "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe\"   %*\r\n");
        assert_eq!(resolve_in(std::slice::from_ref(&dir), "claude"), Some(dir.join("claude.cmd")), "nothing better is there yet");
        file(&package.join("bin").join("claude.exe"), "");
        assert_eq!(resolve_in(std::slice::from_ref(&dir), "claude"), Some(package.join("bin").join("claude.exe")));

        file(&dir.join("tool.cmd"), "IF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n)\r\n\"%_prog%\"  \"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\cli.js\" %*\r\n");
        file(&dir.join("node.exe"), "");
        file(&package.join("cli.js"), "");
        assert_eq!(resolve_in(std::slice::from_ref(&dir), "tool"), Some(package.join("cli.js")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_program_wins_over_a_launcher_and_the_chat_app_is_left_out() {
        let dir = folder("order");
        let (npm, local, store) = (dir.join("npm"), dir.join("local"), dir.join("WindowsApps"));
        file(&npm.join("claude.cmd"), "");
        file(&local.join("claude.exe"), "");
        file(&store.join("claude.exe"), "");
        let dirs = [store.clone(), npm.clone(), local.clone()];
        assert_eq!(resolve_in(&dirs, "claude"), Some(local.join("claude.exe")));
        assert_eq!(resolve_in(&dirs[..2], "claude"), Some(npm.join("claude.cmd")));
        assert_eq!(resolve_in(&dirs[..1], "claude"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_script_is_started_with_node() {
        let cmd = spawn_cli_command(Path::new("cli.js"), &["-p", r#"{"a":1}"#]);
        let args: Vec<_> = cmd.as_std().get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args, ["cli.js", "-p", r#"{"a":1}"#]);
        assert!(Path::new(cmd.as_std().get_program()).file_stem().is_some_and(|name| name == "node"));
        assert_eq!(spawn_cli_command(Path::new("claude.exe"), &[]).as_std().get_program(), "claude.exe");
    }
}
