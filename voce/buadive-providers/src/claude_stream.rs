use crate::discovery::{account_env, resolve_executable, spawn_cli_command};
use crate::family::Family;
use crate::session_profile::{claude_assistant_args, claude_without_hooks, request_only, SessionProfile, TurnClock};
use crate::types::{ChatImage, PermissionAnswer, PermissionRequest, TurnDelta, TurnRequest, TurnResponse};
use anyhow::{anyhow, Context, Result};
use buadive_core::ReasoningEffort;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::ChildStdin;
use tokio::sync::{mpsc, oneshot, Mutex};

/// Shell-safe single-line base system prompt (no quotes/pipes/newlines so Windows `cmd.exe`
/// `.cmd` shims pass it verbatim while replacing Claude Code's heavy coding prompt).
pub(crate) fn compact_base_prompt() -> String {
    format!("You are BUA Dive, a fast {} desktop automation planner. Reply only with one raw JSON object. Never call built-in CLI tools.", buadive_core::paths::OS)
}

/// How long a stopped assistant has to end its tools before its process is killed.
const INTERRUPT_GRACE: Duration = Duration::from_millis(1500);

/// Matches the harness, which starts a new session after this many turns.
const MAX_CLAUDE_HISTORY_TURNS: usize = 10;

/// A request and its reply. The reply is `None` when the turn was cancelled or failed.
type PastTurn = (String, Option<String>);

#[derive(Debug)]
struct ClaudeTurnDone {
    is_error: bool,
    result_text: String,
    fallback_text: String,
}

struct ActiveClaudeTurn {
    delta_tx: mpsc::UnboundedSender<TurnDelta>,
    fallback_text: String,
    done_tx: Option<oneshot::Sender<ClaudeTurnDone>>,
}

struct LiveClaudeProcess {
    model: String,
    effort: ReasoningEffort,
    stdin: Arc<Mutex<ChildStdin>>,
    active_turn: Arc<Mutex<Option<ActiveClaudeTurn>>>,
    child: Arc<Mutex<Option<Family>>>,
    turns_sent: usize,
    /// Which turn it was last used for.
    turn: u64,
    last_system_prompt: String,
    clock: Arc<TurnClock>,
    assistant: bool,
}

/// A dropped assistant turn may be in the middle of a command. Killing Claude would leave that
/// command running, so ask Claude to stop it first.
impl Drop for LiveClaudeProcess {
    fn drop(&mut self) {
        if !self.assistant {
            return;
        }
        let Some(mut child) = self.child.try_lock().ok().and_then(|mut c| c.take()) else { return };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        let stdin = Arc::clone(&self.stdin);
        // The user will not answer these any more.
        let refused = PermissionAnswer::Deny("L'utente ha interrotto la richiesta.".into());
        let mut lines: String =
            self.clock.take_questions().iter().map(|id| permission_response(id, &refused, &Value::Null)).collect();
        runtime.spawn(async move {
            let _ = tokio::time::timeout(INTERRUPT_GRACE, async {
                let request = json!({
                    "type": "control_request",
                    "request_id": uuid::Uuid::new_v4().to_string(),
                    "request": { "subtype": "interrupt" }
                });
                lines.push_str(&format!("{request}\n"));
                {
                    let mut stdin = stdin.lock().await;
                    let _ = stdin.write_all(lines.as_bytes()).await;
                    let _ = stdin.shutdown().await;
                }
                // Claude exits when its input ends.
                drop(stdin);
                let _ = child.wait().await;
            })
            .await;
            let _ = child.kill().await;
        });
    }
}

impl LiveClaudeProcess {
    async fn spawn(
        client: &WarmClaudeClient,
        model: &str,
        effort: ReasoningEffort,
    ) -> Result<Self> {
        let mut cwd = client.profile.working_dir("buadive-claude-cwd")?;

        let exe = &client.exe;
        let mut args = build_claude_profile_args(&client.profile, model, effort)?;
        if let Some((folder, flags)) = &client.custom {
            cwd = folder.clone();
            args = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages"]
                .map(String::from).to_vec();
            args.extend(flags.iter().cloned());
            args.extend(["--effort".into(), claude_effort_arg(effort).into()]);
            if !model.is_empty() {
                args.extend(["--model".into(), model.to_string()]);
            }
        }
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut cmd = spawn_cli_command(exe, &arg_refs);
        cmd.current_dir(&cwd)
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if client.use_env {
            cmd.env_clear()
                .envs(account_env(client.account)?);
        }
        if effort == ReasoningEffort::None {
            cmd.env("MAX_THINKING_TOKENS", "0");
        }
        let assistant = client.profile.is_assistant();
        if assistant {
            // An agent in the background would go on, and ask for permission, after the reply.
            cmd.env("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1");
        }

        let mut child = cmd
            .spawn()
            .map(Family::of)
            .with_context(|| format!("failed to spawn {} stream-json", exe.display()))?;
        let stdin = Arc::new(Mutex::new(child.stdin.take().unwrap()));
        let stdout = child.stdout.take().unwrap();
        let active_turn: Arc<Mutex<Option<ActiveClaudeTurn>>> = Arc::new(Mutex::new(None));
        let active_bg = Arc::clone(&active_turn);
        let clock = Arc::new(TurnClock::default());
        let clock_bg = Arc::clone(&clock);
        // Weak, because Claude ends when the last handle to its input is gone.
        let stdin_bg = Arc::downgrade(&stdin);

        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                clock_bg.event();
                let trimmed = line.trim();
                if !trimmed.starts_with('{') {
                    continue;
                }
                let Ok(evt) = serde_json::from_str::<Value>(trimmed) else {
                    continue;
                };
                {
                    let guard = active_bg.lock().await;
                    let deltas = guard.as_ref().map(|active| &active.delta_tx);
                    if let Some(deltas) = deltas {
                        for tool in claude_tool_events(&evt) {
                            let _ = deltas.send(tool);
                        }
                    }
                    if assistant {
                        answer_control_request(&evt, deltas, &clock_bg, &stdin_bg);
                    }
                }
                match parse_claude_stream_line(&evt) {
                    ClaudeStreamEvent::ThinkingDelta(th) => {
                        let guard = active_bg.lock().await;
                        if let Some(active) = guard.as_ref() {
                            let _ = active.delta_tx.send(TurnDelta::Thought(th));
                        }
                    }
                    ClaudeStreamEvent::TextDelta(tx) => {
                        let guard = active_bg.lock().await;
                        if let Some(active) = guard.as_ref() {
                            let _ = active.delta_tx.send(TurnDelta::Text(tx));
                        }
                    }
                    ClaudeStreamEvent::AssistantFallback(txt) => {
                        let mut guard = active_bg.lock().await;
                        if let Some(active) = guard.as_mut()
                            && !txt.is_empty() {
                                active.fallback_text = txt;
                            }
                    }
                    ClaudeStreamEvent::Result { is_error, text } => {
                        let finished = active_bg.lock().await.take();
                        if let Some(mut active) = finished
                            && let Some(done_tx) = active.done_tx.take() {
                                let _ = done_tx.send(ClaudeTurnDone {
                                    is_error,
                                    result_text: text,
                                    fallback_text: active.fallback_text,
                                });
                            }
                    }
                    ClaudeStreamEvent::Other => {}
                }
            }

            if let Some(mut active) = active_bg.lock().await.take()
                && let Some(done_tx) = active.done_tx.take() {
                    let _ = done_tx.send(ClaudeTurnDone {
                        is_error: true,
                        result_text: "Claude stream-json process exited before result".into(),
                        fallback_text: active.fallback_text,
                    });
                }
        });

        Ok(Self {
            model: model.to_string(),
            effort,
            stdin,
            active_turn,
            child: Arc::new(Mutex::new(Some(child))),
            turns_sent: 0,
            turn: 0,
            last_system_prompt: String::new(),
            clock,
            assistant,
        })
    }

    async fn is_alive(&self) -> bool {
        let mut guard = self.child.lock().await;
        if let Some(child) = guard.as_mut() {
            matches!(child.try_wait(), Ok(None))
        } else {
            false
        }
    }

    async fn shutdown(&self) {
        if let Some(mut child) = self.child.lock().await.take() {
            let _ = child.kill().await;
        }
    }
}

/// Persistent warm bidirectional NDJSON client for Claude Code CLI
/// (`claude -p --input-format stream-json --output-format stream-json`).
/// Keeps process + auth + multi-turn KV-cached conversation alive across steps,
/// supports native base64 image blocks (vision!), streams thoughts/text live,
/// and pre-warms a standby process while idle for 0ms Turn-1 boot!
pub struct WarmClaudeClient {
    exe: PathBuf,
    account: Option<uuid::Uuid>,
    use_env: bool,
    pub(crate) profile: SessionProfile,
    /// Folder and flags that take the place of the profile's.
    custom: Option<(PathBuf, Vec<String>)>,
    /// Takes the place of the profile's time limit.
    patience: Option<std::time::Duration>,
    active: Arc<Mutex<Option<LiveClaudeProcess>>>,
    standby: Arc<Mutex<Option<LiveClaudeProcess>>>,
    /// The conversation lives in the process, which is killed when a turn is cancelled.
    /// Its replacement gets these turns.
    history: Mutex<Vec<PastTurn>>,
    /// How many turns have started. Two can overlap, and the last one to start keeps the conversation.
    started: std::sync::atomic::AtomicU64,
}

impl WarmClaudeClient {
    pub fn new(account: Option<uuid::Uuid>) -> Result<Self> {
        let cmd_name = "claude";
        let exe = resolve_executable(cmd_name)
            .ok_or_else(|| anyhow!("CLI '{}' not found in PATH", cmd_name))?;
        Ok(Self {
            exe,
            account,
            use_env: true,
            profile: SessionProfile::Desktop,
            custom: None,
            patience: None,
            active: Arc::new(Mutex::new(None)),
            standby: Arc::new(Mutex::new(None)),
            history: Mutex::new(Vec::new()),
            started: Default::default(),
        })
    }

    /// A session that starts in `cwd` with `flags`. The streaming protocol, the effort and the
    /// model are added here. Without `--tools` among the flags it has every tool, so pass it.
    pub fn with_flags(mut self, cwd: PathBuf, flags: Vec<String>) -> Self {
        self.custom = Some((cwd, flags));
        self
    }

    /// For work nobody is waiting for, like a web search in the background.
    pub fn with_patience(mut self, limit: std::time::Duration) -> Self {
        self.patience = Some(limit);
        self
    }

    pub fn with_profile(mut self, profile: SessionProfile) -> Self {
        self.profile = profile;
        self
    }

    #[cfg(test)]
    fn for_test_exe(exe: PathBuf) -> Self {
        Self {
            exe,
            account: None,
            use_env: false,
            profile: SessionProfile::Desktop,
            custom: None,
            patience: None,
            active: Arc::new(Mutex::new(None)),
            standby: Arc::new(Mutex::new(None)),
            history: Mutex::new(Vec::new()),
            started: Default::default(),
        }
    }

    /// Pre-spawns a warm standby `claude -p --input-format stream-json` process while idle so
    /// the next command starts with 0ms process startup latency!
    pub async fn prewarm_session(&self, model: &str, effort: ReasoningEffort) -> Result<()> {
        let clean_model = model.trim();
        {
            let guard = self.standby.lock().await;
            if let Some(ref proc) = *guard
                && proc.model == clean_model && proc.effort == effort && proc.is_alive().await {
                    return Ok(());
                }
        }
        let fresh = LiveClaudeProcess::spawn(self, clean_model, effort).await?;
        let old = self.standby.lock().await.replace(fresh);
        if let Some(old_proc) = old {
            old_proc.shutdown().await;
        }
        Ok(())
    }

    pub async fn send_turn(
        &self,
        req: &TurnRequest,
        delta_tx: Option<mpsc::UnboundedSender<TurnDelta>>,
    ) -> Result<TurnResponse> {
        let started = Instant::now();
        let clean_model = req.model.trim();

        // Record the request before anything can cancel it.
        let (earlier, request) = {
            let mut history = self.history.lock().await;
            if req.new_session {
                history.clear();
            }
            let earlier = history.clone();
            let request = if req.images.is_empty() {
                request_only(&req.prompt).to_string()
            } else {
                format!("[{} screenshot(s) attached]\n{}", req.images.len(), req.prompt)
            };
            history.push((request.clone(), None));
            if history.len() > MAX_CLAUDE_HISTORY_TURNS {
                history.remove(0);
            }
            (earlier, request)
        };
        let turn = self.started.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;

        let mut proc = self.take_or_spawn_active(clean_model, req.effort, req.new_session).await?;
        proc.turn = turn;

        // Include full SYSTEM_PROMPT once on turn 1 (or if system_prompt switched mid-session),
        // then omit on follow-up turns so Claude reuses its persistent KV-cached conversation!
        let include_sys = !req.system_prompt.is_empty()
            && (proc.turns_sent == 0 || proc.last_system_prompt != req.system_prompt);
        let mut prompt_text = String::new();
        if include_sys {
            prompt_text.push_str(&req.system_prompt);
            prompt_text.push_str("\n\n");
        }
        if proc.turns_sent == 0 {
            prompt_text.push_str(&earlier_turns_block(&earlier));
        }
        prompt_text.push_str(&req.prompt);
        let payload = build_claude_user_message(&prompt_text, &req.images);

        let (local_tx, mut local_rx) = mpsc::unbounded_channel::<TurnDelta>();
        let (done_tx, done_rx) = oneshot::channel::<ClaudeTurnDone>();
        {
            let mut guard = proc.active_turn.lock().await;
            *guard = Some(ActiveClaudeTurn {
                delta_tx: local_tx,
                fallback_text: String::new(),
                done_tx: Some(done_tx),
            });
        }

        let delta_fwd = delta_tx.clone();
        let collector = tokio::spawn(async move {
            let mut text = String::new();
            let mut thoughts = String::new();
            while let Some(d) = local_rx.recv().await {
                match &d {
                    TurnDelta::Thought(t) => thoughts.push_str(t),
                    TurnDelta::Text(t) => text.push_str(t),
                    TurnDelta::Tool { .. } | TurnDelta::ToolFailed { .. } | TurnDelta::Permission(_) => {}
                }
                if let Some(ref ext) = delta_fwd {
                    let _ = ext.send(d);
                }
            }
            (text, thoughts)
        });

        // Write NDJSON message line to warm Claude stdin
        let sent_at = Instant::now();
        proc.clock.start();
        let write_res = {
            let mut stdin = proc.stdin.lock().await;
            let line = format!("{}\n", payload);
            tokio::time::timeout(Duration::from_secs(10), async {
                stdin.write_all(line.as_bytes()).await?;
                stdin.flush().await?;
                Ok::<_, std::io::Error>(())
            })
            .await
        };

        if let Err(err) = write_res.map_err(|_| anyhow!("Claude stdin write timed out")).and_then(|r| r.map_err(anyhow::Error::from)) {
            proc.active_turn.lock().await.take();
            let _ = collector.await;
            proc.shutdown().await;
            return Err(err);
        }

        let wait_res = tokio::select! {
            biased;
            done = done_rx => Ok(done),
            _ = async {
                match self.patience {
                    Some(limit) => tokio::time::sleep(limit).await,
                    None => self.profile.out_of_time(sent_at, &proc.clock).await,
                }
            } => Err(()),
        };
        let done = match wait_res {
            Ok(Ok(d)) => d,
            Ok(Err(_)) => {
                proc.active_turn.lock().await.take();
                let _ = collector.await;
                proc.shutdown().await;
                return Err(anyhow!("Claude stream-json turn channel closed"));
            }
            Err(_) => {
                proc.active_turn.lock().await.take();
                let _ = collector.await;
                if proc.assistant {
                    // Dropping it stops the running tool first.
                    return Err(anyhow!("Claude stopped responding"));
                }
                proc.shutdown().await;
                return Err(anyhow!("Claude took more than 45 seconds to respond"));
            }
        };

        let (mut text, thoughts) = collector.await.unwrap_or_default();
        if proc.assistant && !done.result_text.trim().is_empty() {
            // The stream also holds what Claude said between one tool and the next.
            text = done.result_text.clone();
        }
        if text.trim().is_empty() {
            if !done.result_text.trim().is_empty() {
                text = done.result_text.clone();
            } else if !done.fallback_text.trim().is_empty() {
                text = done.fallback_text.clone();
            }
        }

        if done.is_error {
            proc.shutdown().await;
            let msg = if !done.result_text.trim().is_empty() {
                done.result_text
            } else {
                "Claude returned an error result".into()
            };
            return Err(anyhow!("Claude error: {msg}"));
        }

        if let Some(past) = self.history.lock().await.iter_mut().rev().find(|past| past.1.is_none() && past.0 == request) {
            past.1 = Some(text.clone());
        }
        proc.turns_sent += 1;
        if include_sys {
            proc.last_system_prompt = req.system_prompt.clone();
        }
        let alive = proc.is_alive().await;
        let mut active = self.active.lock().await;
        if alive && active.as_ref().is_none_or(|other| other.turn < turn) {
            *active = Some(proc);
            drop(active);
        } else {
            drop(active);
            proc.shutdown().await;
        }

        Ok(TurnResponse {
            raw_text: text,
            thoughts,
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    }

    async fn take_or_spawn_active(
        &self,
        model: &str,
        effort: ReasoningEffort,
        new_session: bool,
    ) -> Result<LiveClaudeProcess> {
        let existing = self.active.lock().await.take();
        if let Some(proc) = existing {
            if !new_session
                && proc.model == model
                && proc.effort == effort
                && proc.is_alive().await
            {
                return Ok(proc);
            }
            proc.shutdown().await;
        }

        let standby = self.standby.lock().await.take();
        if let Some(proc) = standby {
            if proc.model == model && proc.effort == effort && proc.is_alive().await {
                tracing::debug!("Using pre-warmed standby Claude stream-json process (0ms spawn!)");
                return Ok(proc);
            }
            proc.shutdown().await;
        }

        LiveClaudeProcess::spawn(self, model, effort).await
    }

    pub async fn cancel_active_turn(&self) {
        if let Some(proc) = self.active.lock().await.take() {
            tokio::spawn(async move {
                proc.shutdown().await;
            });
        }
    }

    pub async fn shutdown(&self) {
        if let Some(proc) = self.active.lock().await.take() {
            proc.shutdown().await;
        }
        if let Some(proc) = self.standby.lock().await.take() {
            proc.shutdown().await;
        }
    }
}

/// Tells a new process what happened before it started.
fn earlier_turns_block(turns: &[PastTurn]) -> String {
    if turns.is_empty() {
        return String::new();
    }
    let mut block = String::from("[EARLIER IN THIS SESSION: context only, do not repeat these actions]\n");
    for (request, reply) in turns {
        let reply = reply.as_deref().unwrap_or("(no reply recorded)");
        block.push_str(&format!("REQUEST: {request}\nYOUR REPLY: {reply}\n"));
    }
    block.push_str("[CURRENT REQUEST]\n");
    block
}

/// Answers what Claude asks its host. A tool waits here until the user of the turn has decided, and
/// without a turn, or when nobody answers, it is refused.
fn answer_control_request(
    evt: &Value,
    deltas: Option<&mpsc::UnboundedSender<TurnDelta>>,
    clock: &Arc<TurnClock>,
    stdin: &Weak<Mutex<ChildStdin>>,
) {
    let Some(id) = evt["request_id"].as_str().map(str::to_string) else { return };
    match evt["type"].as_str() {
        // Claude no longer needs the answer.
        Some("control_cancel_request") => {
            clock.answered(&id);
            return;
        }
        Some("control_request") => {}
        _ => return,
    }
    let request = &evt["request"];
    let (clock, stdin) = (Arc::clone(clock), Weak::clone(stdin));
    let (tool, input) = (request["tool_name"].as_str(), request["input"].clone());
    let question = tool.filter(|_| request["subtype"] == "can_use_tool").map(|tool| {
        clock.ask(&id);
        let (question, answers) = PermissionRequest::new(tool.to_string(), input.clone());
        if let Some(deltas) = deltas {
            let _ = deltas.send(TurnDelta::Permission(question));
        }
        answers
    });
    tokio::spawn(async move {
        let line = match question {
            Some(mut answers) => {
                let refused = || PermissionAnswer::Deny("Nessuno ha dato il permesso.".into());
                let answer = answers.recv().await.unwrap_or_else(refused);
                if !clock.answered(&id) {
                    return;
                }
                permission_response(&id, &answer, &input)
            }
            // Without a reply Claude would wait for it forever.
            None => format!("{}\n", json!({
                "type": "control_response",
                "response": { "subtype": "error", "request_id": id, "error": "Not supported" }
            })),
        };
        let Some(stdin) = stdin.upgrade() else { return };
        let mut stdin = stdin.lock().await;
        if stdin.write_all(line.as_bytes()).await.is_ok() {
            let _ = stdin.flush().await;
        }
    });
}

fn permission_response(id: &str, answer: &PermissionAnswer, input: &Value) -> String {
    let answer = match answer {
        PermissionAnswer::Allow => json!({ "behavior": "allow", "updatedInput": input }),
        PermissionAnswer::Deny(reason) => json!({ "behavior": "deny", "message": reason }),
    };
    let response = json!({ "subtype": "success", "request_id": id, "response": answer });
    format!("{}\n", json!({ "type": "control_response", "response": response }))
}

fn build_claude_profile_args(profile: &SessionProfile, model: &str, effort: ReasoningEffort) -> Result<Vec<String>> {
    let SessionProfile::Assistant { cwd, yolo } = profile else {
        return Ok(build_claude_stream_args(model, effort));
    };
    let mut args: Vec<String> = [
        "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose",
        "--include-partial-messages",
    ]
    .map(String::from)
    .to_vec();
    args.extend(claude_assistant_args(cwd, *yolo)?);
    args.extend(["--effort".into(), claude_effort_arg(effort).into()]);
    if !model.is_empty() && model != "default" {
        args.extend(["--model".into(), model.to_string()]);
    }
    Ok(args)
}

pub(crate) fn build_claude_stream_args(model: &str, effort: ReasoningEffort) -> Vec<String> {
    let mut args = vec![
        "-p".to_string(),
        "--input-format".into(),
        "stream-json".into(),
        "--output-format".into(),
        "stream-json".into(),
        "--verbose".into(),
        "--include-partial-messages".into(),
        "--tools".into(),
        "".into(),
        "--strict-mcp-config".into(),
        "--disable-slash-commands".into(),
        "--no-session-persistence".into(),
        "--system-prompt".into(),
        compact_base_prompt(),
        "--effort".into(),
        claude_effort_arg(effort).into(),
    ];
    args.extend(claude_without_hooks());
    if !model.is_empty() && model != "default" {
        args.push("--model".into());
        args.push(model.to_string());
    }
    args
}

pub(crate) fn claude_effort_arg(effort: ReasoningEffort) -> &'static str {
    match effort {
        ReasoningEffort::None => "low",
        other => other.as_str(),
    }
}

pub(crate) fn build_claude_user_message(prompt_text: &str, images: &[ChatImage]) -> Value {
    let mut content = Vec::with_capacity(images.len() + 1);
    for img in images {
        content.push(json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": img.mime_type,
                "data": img.base64_data
            }
        }));
    }
    content.push(json!({
        "type": "text",
        "text": prompt_text
    }));
    json!({
        "type": "user",
        "message": {
            "role": "user",
            "content": content
        }
    })
}

enum ClaudeStreamEvent {
    ThinkingDelta(String),
    TextDelta(String),
    AssistantFallback(String),
    Result { is_error: bool, text: String },
    Other,
}

/// The tools an assistant message starts, and those whose result came back as an error.
fn claude_tool_events(evt: &Value) -> Vec<TurnDelta> {
    let text = |v: &Value| v.as_str().map(str::to_string);
    evt.pointer("/message/content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|block| match (evt["type"].as_str()?, block["type"].as_str()?) {
            ("assistant", "tool_use") => Some(TurnDelta::Tool {
                id: text(&block["id"]).unwrap_or_default(),
                name: text(&block["name"])?,
                input: block["input"].clone(),
            }),
            ("user", "tool_result") if block["is_error"] == true => {
                Some(TurnDelta::ToolFailed { id: text(&block["tool_use_id"])? })
            }
            _ => None,
        })
        .collect()
}

fn parse_claude_stream_line(evt: &Value) -> ClaudeStreamEvent {
    let etype = evt.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match etype {
        "stream_event" => {
            if let Some(delta) = evt.pointer("/event/delta") {
                let dtype = delta.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if dtype == "thinking_delta" {
                    if let Some(th) = delta.get("thinking").and_then(|v| v.as_str())
                        && !th.is_empty() {
                            return ClaudeStreamEvent::ThinkingDelta(th.to_string());
                        }
                } else if dtype == "text_delta"
                    && let Some(tx) = delta.get("text").and_then(|v| v.as_str())
                        && !tx.is_empty() {
                            return ClaudeStreamEvent::TextDelta(tx.to_string());
                        }
            }
            ClaudeStreamEvent::Other
        }
        "assistant" => {
            let mut out = String::new();
            if let Some(arr) = evt.pointer("/message/content").and_then(|v| v.as_array()) {
                for block in arr {
                    if block.get("type").and_then(|v| v.as_str()) == Some("text")
                        && let Some(t) = block.get("text").and_then(|v| v.as_str()) {
                            out.push_str(t);
                        }
                }
            }
            ClaudeStreamEvent::AssistantFallback(out)
        }
        "result" => {
            let is_error = evt
                .get("is_error")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
                || evt.get("subtype").and_then(|v| v.as_str()) == Some("error_during_execution");
            let text = evt
                .get("result")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            ClaudeStreamEvent::Result { is_error, text }
        }
        _ => ClaudeStreamEvent::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Wraps a Python script in something that can be started like the Claude CLI.
    #[cfg(unix)]
    fn python_shim(script: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let shim = script.with_extension("sh");
        std::fs::write(&shim, format!("#!/bin/sh\nexec python3 \"{}\" \"$@\"\n", script.display())).unwrap();
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
        shim
    }

    /// A launcher like those of npm, so the arguments also pass through `cmd.exe`.
    #[cfg(windows)]
    fn python_shim(script: &Path) -> PathBuf {
        let shim = script.with_extension("cmd");
        std::fs::write(&shim, format!("@python -X utf8 \"{}\" %*\r\n", script.display())).unwrap();
        shim
    }

    fn is_running(pid: &str) -> bool {
        #[cfg(unix)]
        return std::process::Command::new("ps").args(["-p", pid]).output().unwrap().status.success();
        #[cfg(windows)]
        {
            let list = std::process::Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH"]).output().unwrap();
            String::from_utf8_lossy(&list.stdout).split_whitespace().any(|word| word == pid)
        }
    }

    /// Ultron's command line is part of its safety: no tools and no MCP servers.
    #[test]
    fn a_desktop_session_keeps_its_exact_arguments() {
        let args = build_claude_profile_args(&SessionProfile::Desktop, "sonnet", ReasoningEffort::Low).unwrap();
        assert_eq!(args, [
            "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose",
            "--include-partial-messages", "--tools", "", "--strict-mcp-config", "--disable-slash-commands",
            "--no-session-persistence", "--system-prompt", &compact_base_prompt(), "--effort", "low",
            "--settings", r#"{"disableAllHooks":true}"#, "--model", "sonnet",
        ]);
    }

    fn assistant_client(exe: PathBuf, cwd: &Path) -> WarmClaudeClient {
        WarmClaudeClient::for_test_exe(exe)
            .with_profile(SessionProfile::Assistant { cwd: cwd.to_path_buf(), yolo: false })
    }

    fn assistant_request(prompt: &str) -> TurnRequest {
        TurnRequest {
            system_prompt: "Sei un assistente".into(),
            prompt: prompt.into(),
            images: vec![],
            model: "sonnet".into(),
            effort: ReasoningEffort::Low,
            new_session: false,
        }
    }

    #[tokio::test]
    async fn an_assistant_works_in_its_folder_reports_tools_and_returns_the_last_message() {
        let dir = std::env::temp_dir().join(format!("buadive-mock-claude-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("mock_claude.py");
        std::fs::write(&script, r#"import sys, json, os
def say(e): print(json.dumps(e), flush=True)
def text(t): say({"type":"stream_event","event":{"delta":{"type":"text_delta","text":t}}})
for line in sys.stdin:
    text("Controllo le note.")
    say({"type":"assistant","message":{"content":[{"type":"text","text":"Controllo le note."},{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"index.md"}},{"type":"tool_use","id":"t2","name":"Bash","input":{}}]}})
    say({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"..."},{"type":"tool_result","tool_use_id":"t2","is_error":True,"content":"denied"}]}})
    out = json.dumps({"cwd": os.getcwd(), "args": sys.argv[1:]})
    text(out)
    say({"type":"result","is_error":False,"result":out})
"#).unwrap();
        let client = assistant_client(python_shim(&script), &dir);
        let (tx, mut rx) = mpsc::unbounded_channel();
        let reply = client.send_turn(&assistant_request("Cosa dicono le note?"), Some(tx)).await.unwrap();
        let seen: Value = serde_json::from_str(&reply.raw_text).expect("only the last message");
        assert_eq!(std::fs::canonicalize(seen["cwd"].as_str().unwrap()).unwrap(), std::fs::canonicalize(&dir).unwrap());
        let args: Vec<&str> = seen["args"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
        assert!(args.windows(2).any(|w| w == ["--permission-mode", "default"]), "{args:?}");
        assert!(!args.contains(&"--strict-mcp-config") && !args.contains(&"--tools"), "{args:?}");
        let (mut tools, mut failed) = (Vec::new(), Vec::new());
        while let Ok(delta) = rx.try_recv() {
            match delta {
                TurnDelta::Tool { id, name, input } => tools.push((id, name, input)),
                TurnDelta::ToolFailed { id } => failed.push(id),
                _ => {}
            }
        }
        assert_eq!(tools, [
            ("t1".to_string(), "Read".to_string(), json!({"file_path": "index.md"})),
            ("t2".to_string(), "Bash".to_string(), json!({})),
        ]);
        assert_eq!(failed, ["t2"]);
        client.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn stopping_an_assistant_asks_claude_to_end_its_tool_and_then_ends_the_process() {
        let dir = std::env::temp_dir().join(format!("buadive-mock-claude-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("mock_claude.py");
        // Notes what it receives while a tool runs, and never answers.
        std::fs::write(&script, r#"import sys, json, os, time
log = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "log.txt"), "a", newline="\n")
log.write(f"pid {os.getpid()}\n"); log.flush()
for line in sys.stdin:
    msg = json.loads(line)
    log.write((msg.get("request") or {}).get("subtype", "user") + "\n"); log.flush()
    if msg["type"] == "user":
        print(json.dumps({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{}}]}}), flush=True)
log.write("input closed\n"); log.flush()
time.sleep(60)
"#).unwrap();
        let client = assistant_client(python_shim(&script), &dir);
        let (tx, mut rx) = mpsc::unbounded_channel();
        let request = assistant_request("Avvia lo script");
        tokio::select! {
            _ = client.send_turn(&request, Some(tx)) => panic!("the mock never answers"),
            tool = rx.recv() => assert!(matches!(tool, Some(TurnDelta::Tool { .. }))),
        }
        client.cancel_active_turn().await;
        let log = || std::fs::read_to_string(dir.join("log.txt")).unwrap_or_default();
        let pid = log().lines().next().unwrap().trim_start_matches("pid ").to_string();
        let alive = || is_running(&pid);
        let deadline = Instant::now() + Duration::from_secs(10);
        while alive() && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!alive(), "the process must not outlive the stop");
        assert!(log().contains("user\ninterrupt\ninput closed"), "{}", log());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Asks for permission like Claude Code 2.1 and replies with the answers it got.
    const ASKING: &str = r#"import sys, json
def say(e): print(json.dumps(e), flush=True)
def ask(i, subtype, **k): say({"type":"control_request","request_id":i,"request":dict(subtype=subtype, **k)})
def answer():
    r = json.loads(sys.stdin.readline())["response"]
    return [r["request_id"], r["subtype"], r.get("response")]
for line in sys.stdin:
    ask("p1", "can_use_tool", tool_name="Write", input={"file_path":"a.md"})
    ask("p2", "can_use_tool", tool_name="Bash", input={"command":"ls"})
    ask("e1", "elicitation", message="?")
    got = sorted([answer(), answer(), answer()])
    say({"type":"result","is_error":False,"result":json.dumps(got)})
"#;

    #[tokio::test]
    async fn a_tool_waits_for_an_answer() {
        let dir = std::env::temp_dir().join(format!("buadive-mock-claude-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("mock_claude.py");
        std::fs::write(&script, ASKING).unwrap();
        let client = assistant_client(python_shim(&script), &dir);
        let not_supported = json!(["e1", "error", null]);

        let (tx, mut rx) = mpsc::unbounded_channel();
        let answering = tokio::spawn(async move {
            while let Some(delta) = rx.recv().await {
                match delta {
                    TurnDelta::Permission(p) if p.tool == "Write" => {
                        assert_eq!(p.input, json!({"file_path": "a.md"}));
                        p.allow();
                    }
                    TurnDelta::Permission(p) => p.deny("Meglio di no."),
                    _ => {}
                }
            }
        });
        let reply = client.send_turn(&assistant_request("Scrivi"), Some(tx)).await.unwrap();
        answering.await.unwrap();
        assert_eq!(serde_json::from_str::<Value>(&reply.raw_text).unwrap(), json!([
            not_supported,
            ["p1", "success", {"behavior": "allow", "updatedInput": {"file_path": "a.md"}}],
            ["p2", "success", {"behavior": "deny", "message": "Meglio di no."}],
        ]));

        // With nobody listening, or with someone who drops the question, the answer is no.
        let (tx, mut rx) = mpsc::unbounded_channel();
        let ignoring = tokio::spawn(async move { while rx.recv().await.is_some() {} });
        for listener in [None, Some(tx)] {
            let reply = client.send_turn(&assistant_request("Scrivi"), listener).await.unwrap();
            let got: Value = serde_json::from_str(&reply.raw_text).unwrap();
            assert!(got[1][2]["behavior"] == "deny" && got[2][2]["behavior"] == "deny", "{got}");
        }
        ignoring.await.unwrap();
        client.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn stopping_refuses_the_open_questions_first() {
        let dir = std::env::temp_dir().join(format!("buadive-mock-claude-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("mock_claude.py");
        std::fs::write(&script, r#"import sys, json, os
log = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "log.txt"), "a", newline="\n")
sys.stdin.readline()
print(json.dumps({"type":"control_request","request_id":"p1","request":{"subtype":"can_use_tool","tool_name":"Write","input":{}}}), flush=True)
for line in sys.stdin:
    m = json.loads(line)
    log.write(m["response"]["response"]["behavior"] + "\n" if "response" in m else m["request"]["subtype"] + "\n"); log.flush()
log.write("end\n"); log.flush()
"#).unwrap();
        let client = assistant_client(python_shim(&script), &dir);
        let (tx, mut rx) = mpsc::unbounded_channel();
        let request = assistant_request("Scrivi");
        let question = tokio::select! {
            _ = client.send_turn(&request, Some(tx)) => panic!("the mock never answers"),
            delta = rx.recv() => delta,
        };
        assert!(matches!(question, Some(TurnDelta::Permission(_))));
        let log = || std::fs::read_to_string(dir.join("log.txt")).unwrap_or_default();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !log().ends_with("end\n") && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        // An answer that comes too late changes nothing.
        if let Some(TurnDelta::Permission(p)) = question {
            p.allow();
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(log(), "deny\ninterrupt\nend\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn builds_stream_json_args_and_multimodal_user_messages() {
        let args = build_claude_stream_args("claude-sonnet-5-6", ReasoningEffort::XHigh);
        assert!(args.contains(&"--input-format".to_string()));
        assert!(args.contains(&"--strict-mcp-config".to_string()));
        assert!(args.contains(&"--disable-slash-commands".to_string()));
        assert!(args.contains(&"xhigh".to_string()));
        assert!(args.contains(&"claude-sonnet-5-6".to_string()));
        let off_args = build_claude_stream_args("claude-sonnet-5-6", ReasoningEffort::None);
        assert!(off_args.windows(2).any(|w| w == ["--effort", "low"]));

        let msg = build_claude_user_message(
            "Click Send",
            &[ChatImage {
                mime_type: "image/jpeg".into(),
                base64_data: "abc123".into(),
            }],
        );
        assert_eq!(msg["type"], "user");
        assert_eq!(msg["message"]["role"], "user");
        assert_eq!(msg["message"]["content"][0]["type"], "image");
        assert_eq!(msg["message"]["content"][0]["source"]["media_type"], "image/jpeg");
        assert_eq!(msg["message"]["content"][0]["source"]["data"], "abc123");
        assert_eq!(msg["message"]["content"][1]["type"], "text");
        assert_eq!(msg["message"]["content"][1]["text"], "Click Send");
    }

    #[tokio::test]
    async fn persistent_warm_claude_reuses_process_streams_deltas_and_caches_system_prompt() {
        // Spawn a mock Python script speaking Claude Code's exact stream-json NDJSON protocol
        let dir = std::env::temp_dir().join(format!("buadive-mock-claude-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let py_script = dir.join("mock_claude.py");
        std::fs::write(
            &py_script,
            r#"import sys, json, os
turn = 0
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    msg = json.loads(line)
    turn += 1
    blocks = msg["message"]["content"]
    has_img = any(b.get("type") == "image" for b in blocks)
    txt = next((b.get("text", "") for b in blocks if b.get("type") == "text"), "")
    has_sys = "SYS_CONTRACT" in txt
    print(json.dumps({"type":"stream_event","event":{"delta":{"type":"thinking_delta","thinking":f"t{turn}"}}}), flush=True)
    out = json.dumps({"done": f"pid={os.getpid()} turn={turn} img={has_img} sys={has_sys}"})
    print(json.dumps({"type":"stream_event","event":{"delta":{"type":"text_delta","text":out}}}), flush=True)
    print(json.dumps({"type":"result","is_error":False,"result":out}), flush=True)
"#,
        )
        .unwrap();
        let client = WarmClaudeClient::for_test_exe(python_shim(&py_script));
        let (tx, mut rx) = mpsc::unbounded_channel();

        // Turn 1: sends SYS_CONTRACT + image
        let r1 = client
            .send_turn(
                &TurnRequest {
                    system_prompt: "SYS_CONTRACT".into(),
                    prompt: "Step 1".into(),
                    images: vec![ChatImage {
                        mime_type: "image/jpeg".into(),
                        base64_data: "AAAA".into(),
                    }],
                    model: "claude-sonnet-5-6".into(),
                    effort: ReasoningEffort::Low,
                    new_session: true,
                },
                Some(tx.clone()),
            )
            .await
            .unwrap();
        assert!(r1.raw_text.contains("turn=1"), "r1={}", r1.raw_text);
        assert!(r1.raw_text.contains("img=True"), "r1={}", r1.raw_text);
        assert!(r1.raw_text.contains("sys=True"), "r1={}", r1.raw_text);
        assert_eq!(r1.thoughts, "t1");

        // Turn 2: reuses the EXACT SAME warm process (turn=2, same PID!) and skips re-sending SYS_CONTRACT!
        let r2 = client
            .send_turn(
                &TurnRequest {
                    system_prompt: "SYS_CONTRACT".into(),
                    prompt: "Step 2".into(),
                    images: vec![],
                    model: "claude-sonnet-5-6".into(),
                    effort: ReasoningEffort::Low,
                    new_session: false,
                },
                Some(tx),
            )
            .await
            .unwrap();
        assert!(r2.raw_text.contains("turn=2"), "r2={}", r2.raw_text);
        assert!(r2.raw_text.contains("img=False"), "r2={}", r2.raw_text);
        assert!(r2.raw_text.contains("sys=False"), "r2={}", r2.raw_text);
        assert_eq!(r2.thoughts, "t2");

        // Verify live deltas streamed through the channel
        let mut got_thought = false;
        while let Ok(d) = rx.try_recv() {
            if matches!(d, TurnDelta::Thought(_)) {
                got_thought = true;
            }
        }
        assert!(got_thought);

        client.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Correcting the user's request mid-turn kills the process that holds the conversation.
    #[tokio::test]
    async fn a_cancelled_turn_does_not_lose_the_earlier_steps() {
        let dir = std::env::temp_dir().join(format!("buadive-mock-claude-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("mock_claude.py");
        // Replies with everything it was sent, except to a prompt containing HANG.
        std::fs::write(
            &script,
            r#"import sys, json
for line in sys.stdin:
    text = json.loads(line)["message"]["content"][-1]["text"]
    print(json.dumps({"type":"stream_event","event":{"delta":{"type":"thinking_delta","thinking":"received"}}}), flush=True)
    if "HANG" not in text.split("CURRENT:")[-1]:
        print(json.dumps({"type":"result","is_error":False,"result":"REPLY<" + text + ">"}), flush=True)
"#,
        )
        .unwrap();
        let client = WarmClaudeClient::for_test_exe(python_shim(&script));
        let request = |prompt: &str, new_session| TurnRequest {
            system_prompt: "SYS_CONTRACT".into(),
            prompt: format!("CURRENT:{prompt}"),
            images: vec![],
            model: "claude-sonnet-5-6".into(),
            effort: ReasoningEffort::Low,
            new_session,
        };

        client.send_turn(&request("open mail", true), None).await.unwrap();

        // The user corrects the request while Claude is still working on it.
        let (tx, mut rx) = mpsc::unbounded_channel();
        let interrupted = request("HANG write to Bob", false);
        tokio::select! {
            _ = client.send_turn(&interrupted, Some(tx)) => panic!("the mock never answers this"),
            received = rx.recv() => assert!(received.is_some()),
        }
        client.cancel_active_turn().await;

        let r = client.send_turn(&request("write to Ann", false), None).await.unwrap().raw_text;
        assert!(r.contains("SYS_CONTRACT"), "{r}");
        assert!(r.contains("open mail") && r.contains("REPLY<"), "{r}");
        assert!(r.contains("write to Bob"), "{r}");
        assert!(r.ends_with("CURRENT:write to Ann>"), "{r}");

        // The new process now knows the earlier steps, so they are sent only once.
        let r = client.send_turn(&request("send it", false), None).await.unwrap().raw_text;
        assert_eq!(r, "REPLY<CURRENT:send it>");

        // A new session starts without them.
        client.cancel_active_turn().await;
        let r = client.send_turn(&request("open maps", true), None).await.unwrap().raw_text;
        assert!(!r.contains("mail") && !r.contains("Ann"), "{r}");

        client.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
