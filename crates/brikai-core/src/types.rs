use crate::provider::ProviderId;
use serde::{Deserialize, Serialize};

pub const DEFAULT_TITLE: &str = "New chat";

/// The id of the bot every person starts with. It does everything and can't be deleted.
pub const KODEX_ID: &str = "kodex";

pub(crate) fn kodex_id() -> String {
    KODEX_ID.to_string()
}

/// Tokens a provider reported for one or more requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    /// Everything sent to the model: instructions, memory, files and the conversation.
    #[serde(default)]
    pub prompt: u64,
    /// The visible answer.
    #[serde(default)]
    pub output: u64,
    /// Reasoning the model did before answering. Billed as output but not shown.
    #[serde(default)]
    pub thoughts: u64,
}

impl Usage {
    pub fn total(&self) -> u64 {
        self.prompt + self.output + self.thoughts
    }
    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }
    pub fn add(&mut self, other: &Usage) {
        self.prompt += other.prompt;
        self.output += other.output;
        self.thoughts += other.thoughts;
    }
}

/// A bot is a named helper with its own memory and its own speciality. Bots are separate from the Studio agent.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Bot {
    pub id: String,
    pub name: String,
    /// A small picture as a `data:image/...;base64,` URL, kept on this computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// What this bot is for. Empty means it does everything.
    #[serde(default)]
    pub speciality: String,
    #[serde(default)]
    pub created: u64,
    /// True for Kodex, the bot everyone has.
    #[serde(default)]
    pub builtin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    #[default]
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Model,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepStatus {
    Running,
    Done,
    Denied,
    Failed,
}

/// One thing the agent did in Roblox Studio while answering, such as reading or editing a script.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub tool: String,
    /// The script or place the step is about, for display.
    pub target: String,
    pub status: StepStatus,
    /// Why it failed or was declined, or a short result such as "+6 -3 lines".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub role: Role,
    pub text: String,
    pub ts: u64,
    /// True for a message that records a failed request, so the UI can style it and it is never sent back to the model.
    #[serde(default)]
    pub error: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
}

/// A file the user added to a chat. Text files keep `text`, images and PDFs keep `data_b64`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextFile {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub size: u64,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub data_b64: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    pub id: String,
    pub title: String,
    pub created: u64,
    pub updated: u64,
    pub model: String,
    pub effort: Effort,
    pub messages: Vec<Message>,
    #[serde(default)]
    pub files: Vec<ContextFile>,
    /// A Brik Studio chat: the agent can read and edit the connected Roblox Studio project.
    #[serde(default)]
    pub studio: bool,
    /// The bot this chat belongs to.
    #[serde(default = "kodex_id")]
    pub bot_id: String,
    /// Who answers this chat. Chats made before providers existed were all Gemini.
    #[serde(default)]
    pub provider: ProviderId,
    /// What the provider reported for the most recent request in this chat. `prompt` is the size of the context at that point.
    #[serde(default)]
    pub last_usage: Option<Usage>,
}

/// What the interface receives: the chat without file contents.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatView {
    pub id: String,
    pub title: String,
    pub created: u64,
    pub updated: u64,
    pub model: String,
    pub effort: Effort,
    pub messages: Vec<Message>,
    pub files: Vec<FileInfo>,
    pub studio: bool,
    pub bot_id: String,
    pub provider: ProviderId,
    pub last_usage: Option<Usage>,
}

impl From<&ContextFile> for FileInfo {
    fn from(f: &ContextFile) -> Self {
        FileInfo { id: f.id.clone(), name: f.name.clone(), mime: f.mime.clone(), size: f.size }
    }
}

impl Chat {
    pub fn view(&self) -> ChatView {
        ChatView {
            id: self.id.clone(),
            title: self.title.clone(),
            created: self.created,
            updated: self.updated,
            model: self.model.clone(),
            effort: self.effort,
            messages: self.messages.clone(),
            files: self.files.iter().map(FileInfo::from).collect(),
            studio: self.studio,
            bot_id: self.bot_id.clone(),
            provider: self.provider,
            last_usage: self.last_usage,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatSummary {
    pub id: String,
    pub title: String,
    pub updated: u64,
    #[serde(default)]
    pub studio: bool,
    #[serde(default = "kodex_id")]
    pub bot_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryItem {
    pub id: String,
    pub text: String,
    pub created: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub chat_id: String,
    pub title: String,
    pub snippet: String,
    pub updated: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    /// How many tokens the model accepts in one request, when the provider says.
    #[serde(default)]
    pub input_limit: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// The provider chosen last. New chats start with it.
    #[serde(default)]
    pub provider: ProviderId,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Effort,
}
