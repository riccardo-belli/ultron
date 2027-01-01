use buadive_core::ReasoningEffort;

#[derive(Debug, Clone)]
pub struct ChatImage {
    pub mime_type: String,
    pub base64_data: String,
}

#[derive(Debug, Clone)]
pub struct TurnRequest {
    pub system_prompt: String,
    pub prompt: String,
    pub images: Vec<ChatImage>,
    pub model: String,
    pub effort: ReasoningEffort,
    /// True on step 1 of a task (starts a fresh session); false reuses the warm one.
    pub new_session: bool,
}

/// A tool that waits for an answer before it runs. Dropping the request refuses it.
#[derive(Debug, Clone)]
pub struct PermissionRequest {
    pub tool: String,
    pub input: serde_json::Value,
    answer: tokio::sync::mpsc::UnboundedSender<PermissionAnswer>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionAnswer {
    Allow,
    /// With the reason, for the model.
    Deny(String),
}

impl PermissionRequest {
    pub fn new(
        tool: String,
        input: serde_json::Value,
    ) -> (Self, tokio::sync::mpsc::UnboundedReceiver<PermissionAnswer>) {
        let (answer, answers) = tokio::sync::mpsc::unbounded_channel();
        (Self { tool, input, answer }, answers)
    }

    pub fn allow(self) {
        let _ = self.answer.send(PermissionAnswer::Allow);
    }

    pub fn deny(self, reason: &str) {
        let _ = self.answer.send(PermissionAnswer::Deny(reason.to_string()));
    }
}

#[derive(Debug, Clone)]
pub enum TurnDelta {
    Thought(String),
    Text(String),
    /// A tool the CLI runs by itself. Only `SessionProfile::Assistant` sessions send it.
    Tool { id: String, name: String, input: serde_json::Value },
    /// The tool with this id was refused or ended with an error.
    ToolFailed { id: String },
    /// Claude wants to know whether an assistant's tool may run.
    Permission(PermissionRequest),
}

#[derive(Debug, Clone)]
pub struct TurnResponse {
    pub raw_text: String,
    pub thoughts: String,
    pub elapsed_ms: u64,
}
