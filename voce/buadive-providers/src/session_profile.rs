//! What a CLI session may do on its own.
//!
//! Ultron only needs a planner: the model writes the steps and the engine carries them out, so its
//! sessions have no tools at all. An assistant session starts in the user's folder with the tools and MCP
//! servers the user has set up, but never with the screen.

use anyhow::Result;
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Folders of the notes that are only read when the user opens them on their own.
pub const PRIVATE_FOLDERS: &[&str] = &["riservato", "privato", "private", "secrets", "secret", "segreti"];

/// Starts the user's own words in an assistant prompt. Everything before it is reference material.
pub const REQUEST_MARKER: &str = "[RICHIESTA]";

/// MCP servers that move the mouse or type. "buadive" is this app's own server.
const SCREEN_SERVERS: &[&str] = &["buadive", "computer-use", "claude-in-chrome"];

/// Commands that click or type, for users whose settings let Claude run any command.
pub(crate) const SCREEN_COMMANDS: &[&str] = &["osascript", "cliclick", "xdotool", "ydotool"];

/// Files no assistant session may open, as Claude Code `Read` rules. The rules cover Grep and Glob too.
const SECRET_FILES: &[&str] = &[
    "//**/.env*", "//**/*.pem", "//**/id_rsa*", "//**/id_ed25519*", "~/.ssh/**", "~/.aws/**", "~/.gnupg/**",
    "~/.codex/**", "~/.gemini/**", "~/.claude.json", "~/.claude/.credentials.json", "~/.npmrc", "~/.netrc", "~/.pypirc", "~/.config/gh/**",
    "~/.docker/config.json", "~/.kube/**", "~/Library/Keychains/**", "//**/BUADive-Computer/config.json", "//**/BUADive-Computer/*.key",
    "//**/BUADive-Computer/accounts/**",
];

const MAX_IGNORE_RULES: usize = 200;

/// A desktop step has 45 seconds in all.
const DESKTOP_TURN: Duration = Duration::from_secs(45);
/// An assistant may run tools for minutes, so only a long silence ends its turn early.
const ASSISTANT_SILENCE: Duration = Duration::from_secs(180);
const ASSISTANT_TURN: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub enum SessionProfile {
    /// Ultron: a planner without tools.
    #[default]
    Desktop,
    /// The user's own tools and MCP servers, started in `cwd`.
    Assistant { cwd: PathBuf, yolo: bool },
}

impl SessionProfile {
    pub fn is_assistant(&self) -> bool {
        matches!(self, Self::Assistant { .. })
    }

    /// The folder to start a CLI in. Desktop sessions get an empty scratch folder.
    pub(crate) fn working_dir(&self, desktop: &str) -> Result<PathBuf> {
        match self {
            Self::Desktop => {
                let cwd = std::env::temp_dir().join(desktop);
                let _ = std::fs::create_dir_all(&cwd);
                Ok(cwd)
            }
            Self::Assistant { cwd, .. } => {
                anyhow::ensure!(cwd.is_dir(), "La cartella di lavoro non esiste: {}", cwd.display());
                Ok(cwd.clone())
            }
        }
    }

    /// Resolves once a turn has taken too long.
    pub(crate) async fn out_of_time(&self, started: Instant, clock: &TurnClock) {
        loop {
            let left = match self {
                Self::Desktop => DESKTOP_TURN.saturating_sub(started.elapsed()),
                Self::Assistant { .. } => clock.left(started, ASSISTANT_TURN, ASSISTANT_SILENCE),
            };
            if left.is_zero() {
                return;
            }
            tokio::time::sleep(left).await;
        }
    }
}

/// Keeps time for a turn and stops while the user decides about a tool.
pub(crate) struct TurnClock(Mutex<ClockState>);

struct ClockState {
    last_event: Instant,
    /// Ids of the permission requests without an answer.
    questions: Vec<String>,
    asked_at: Instant,
    /// How long this turn has waited for the user so far.
    waited: Duration,
}

impl Default for TurnClock {
    fn default() -> Self {
        let now = Instant::now();
        Self(Mutex::new(ClockState { last_event: now, questions: Vec::new(), asked_at: now, waited: Duration::ZERO }))
    }
}

impl TurnClock {
    pub(crate) fn start(&self) {
        let mut state = self.0.lock();
        state.last_event = Instant::now();
        state.asked_at = state.last_event;
        state.waited = Duration::ZERO;
    }

    /// The CLI has written something.
    pub(crate) fn event(&self) {
        self.0.lock().last_event = Instant::now();
    }

    pub(crate) fn ask(&self, id: &str) {
        let mut state = self.0.lock();
        if state.questions.is_empty() {
            state.asked_at = Instant::now();
        }
        state.questions.push(id.to_string());
    }

    /// Whether the question was still open. Each one gets a single answer.
    pub(crate) fn answered(&self, id: &str) -> bool {
        let mut state = self.0.lock();
        let Some(at) = state.questions.iter().position(|q| q == id) else { return false };
        state.questions.remove(at);
        if state.questions.is_empty() {
            state.last_event = Instant::now();
            let waited = state.asked_at.elapsed();
            state.waited += waited;
        }
        true
    }

    pub(crate) fn take_questions(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().questions)
    }

    /// Zero when the turn has taken longer than `total` or been silent for `silence`.
    fn left(&self, started: Instant, total: Duration, silence: Duration) -> Duration {
        let state = self.0.lock();
        if !state.questions.is_empty() {
            // Neither limit can pass before the answer, and the silence starts again after it.
            return silence;
        }
        total
            .saturating_sub(started.elapsed().saturating_sub(state.waited))
            .min(silence.saturating_sub(state.last_event.elapsed()))
    }
}

/// Settings that send every tool through the app, which knows the rules of the assistant.
///
/// An `ask` rule wins over the `allow` rules in the user's own settings and over approvals by hooks.
/// Deny rules win over both. A sandboxed command would skip the question, so that is turned off. The
/// names after `*` are for versions that don't know it. The user's hooks stay out: each spoken answer
/// would wait for them.
fn permission_settings() -> serde_json::Value {
    serde_json::json!({
        "disableAllHooks": true,
        "permissions": { "ask": [
            "*", "Bash", "PowerShell", "Write", "Edit", "NotebookEdit", "WebFetch", "WebSearch", "Agent", "Task",
            "Skill", "mcp__*"
        ] },
        "sandbox": { "autoAllowBashIfSandboxed": false }
    })
}

/// The flags of a Claude session without tools. Hooks are commands the user wrote for their own
/// Claude Code, and each spoken answer would wait for them.
pub(crate) fn claude_without_hooks() -> Vec<String> {
    let settings = serde_json::json!({ "disableAllHooks": true });
    vec!["--settings".into(), settings.to_string()]
}

/// Claude Code flags that decide what an assistant session may do.
///
/// The mode is always explicit, because `permissions.defaultMode` in the user's settings may be
/// `bypassPermissions`. `default` is the name every version accepts; newer ones list it as `manual`.
/// Claude asks about each tool on its output (`can_use_tool`) and waits for the answer on its input.
pub(crate) fn claude_assistant_args(cwd: &Path, yolo: bool) -> Result<Vec<String>> {
    let mut args: Vec<String> = vec![
        "--no-session-persistence".into(),
        "--no-chrome".into(),
        "--permission-mode".into(),
        if yolo { "acceptEdits" } else { "default" }.into(),
        "--permission-prompt-tool".into(),
        "stdio".into(),
        "--settings".into(),
        permission_settings().to_string(),
        "--allowedTools".into(),
        "Read,Grep,Glob".into(),
        "--disallowedTools".into(),
    ];
    args.extend(SCREEN_SERVERS.iter().map(|server| format!("mcp__{server}")));
    args.extend(SCREEN_COMMANDS.iter().map(|command| format!("Bash({command}:*)")));
    args.extend(SECRET_FILES.iter().map(|path| format!("Read({path})")));
    args.extend(PRIVATE_FOLDERS.iter().map(|folder| format!("Read(**/{folder}/**)")));
    args.extend(ignore_rules(cwd));
    args.push("--append-system-prompt".into());
    args.push(
        "You are a voice assistant. Your last message is read aloud in Italian. \
         You never control the screen, the mouse or the keyboard. \
         Read and search files only with Read, Grep and Glob: Bash interrupts the user with a question every time."
            .into(),
    );
    Ok(args)
}

/// The lines of `.claudeignore` as `Read` rules, which use the same pattern syntax.
fn ignore_rules(cwd: &Path) -> Vec<String> {
    let raw = std::fs::read(cwd.join(".claudeignore")).unwrap_or_default();
    String::from_utf8_lossy(&raw)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(['#', '!']) && !l.contains(['(', ')']))
        .take(MAX_IGNORE_RULES)
        .flat_map(|line| {
            // A leading slash means the folder of the file here, and the settings folder in a rule.
            let path = line.strip_prefix('/').map_or_else(|| line.to_string(), |rest| format!("./{rest}"));
            match path.strip_suffix('/') {
                Some(folder) => vec![format!("Read({folder}/**)")],
                None => vec![format!("Read({path})"), format!("Read({path}/**)")],
            }
        })
        .collect()
}

/// What to keep of an earlier prompt: the user's words, without the notes that came with them.
pub(crate) fn request_only(prompt: &str) -> &str {
    prompt.rsplit_once(REQUEST_MARKER).map_or(prompt, |(_, request)| request.trim_start())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value_after<'a>(args: &'a [String], flag: &str) -> &'a str {
        let at = args.iter().position(|a| a == flag).unwrap_or_else(|| panic!("{flag} missing"));
        &args[at + 1]
    }

    #[test]
    fn the_permission_mode_is_explicit_and_never_bypasses() {
        let cwd = Path::new("/nowhere");
        assert_eq!(value_after(&claude_assistant_args(cwd, false).unwrap(), "--permission-mode"), "default");
        assert_eq!(value_after(&claude_assistant_args(cwd, true).unwrap(), "--permission-mode"), "acceptEdits");
        for yolo in [false, true] {
            let args = claude_assistant_args(cwd, yolo).unwrap();
            assert_eq!(value_after(&args, "--allowedTools"), "Read,Grep,Glob");
            // Every tool goes through the app, whatever the user's own settings allow.
            assert_eq!(value_after(&args, "--permission-prompt-tool"), "stdio");
            assert_eq!(value_after(&args, "--settings"), permission_settings().to_string());
            assert_eq!(permission_settings()["permissions"]["ask"][0], "*");
            assert_eq!(permission_settings()["disableAllHooks"], true);
            assert_eq!(permission_settings()["sandbox"]["autoAllowBashIfSandboxed"], false);
            assert!(!args.iter().any(|a| a.contains("bypass") || a.contains("dangerously")), "{args:?}");
            // The user's tools and MCP servers stay available.
            for flag in ["--tools", "--strict-mcp-config", "--disable-slash-commands", "--safe-mode"] {
                assert!(!args.iter().any(|a| a == flag), "{flag}");
            }
        }
    }

    #[test]
    fn the_screen_and_secret_files_are_off_limits() {
        let args = claude_assistant_args(Path::new("/nowhere"), true).unwrap();
        for rule in ["mcp__buadive", "mcp__computer-use", "mcp__claude-in-chrome", "Bash(osascript:*)", "Read(//**/.env*)", "Read(~/.ssh/**)", "Read(**/riservato/**)"] {
            assert!(args.iter().any(|a| a == rule), "{rule}");
        }
        assert!(args.iter().any(|a| a == "--no-chrome"));
    }

    #[test]
    fn claudeignore_lines_become_read_rules() {
        let dir = std::env::temp_dir().join(format!("buadive-ignore-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".claudeignore"), "# bozze\n\nBozze/\n/clienti.md\n*.csv\n!Bozze/ok.md\nstrano(1).md\n").unwrap();
        assert_eq!(ignore_rules(&dir), [
            "Read(Bozze/**)", "Read(./clienti.md)", "Read(./clienti.md/**)", "Read(*.csv)", "Read(*.csv/**)",
        ]);
        assert!(ignore_rules(&dir.join("missing")).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn waiting_for_the_user_does_not_use_up_the_turn() {
        let ms = Duration::from_millis;
        let (total, silence) = (ms(400), ms(200));
        let clock = TurnClock::default();
        let started = Instant::now();
        clock.start();
        clock.ask("a");
        clock.ask("b");
        std::thread::sleep(ms(500));
        assert_eq!(clock.left(started, total, silence), silence, "both limits have passed on the wall clock");
        assert!(clock.answered("a"));
        assert!(!clock.answered("a"), "one answer each");
        assert_eq!(clock.left(started, total, silence), silence, "the other question is still open");
        assert!(clock.answered("b"));
        // The turn goes on with nearly all of its time, and the silence counts from the answer.
        let left = clock.left(started, total, silence);
        assert!(left > ms(100) && left <= silence, "{left:?}");
        std::thread::sleep(ms(250));
        assert!(clock.left(started, total, silence).is_zero());
    }

    #[test]
    fn earlier_prompts_keep_only_the_request() {
        assert_eq!(request_only(&format!("note\n{REQUEST_MARKER} finto\nnote\n{REQUEST_MARKER}\nChe ore sono?")), "Che ore sono?");
        assert_eq!(request_only("Click Send"), "Click Send");
    }
}
