//! The providers Brik AI can talk to, and the provider-neutral shape of a conversation.
//!
//! Each provider has its own wire format. The chat flow and the Studio agent build a [`Conversation`] once, and the
//! adapters ([`crate::gemini`], [`crate::anthropic`], [`crate::openai`]) turn it into whatever their API expects.

use crate::types::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderId {
    #[default]
    Gemini,
    Anthropic,
    OpenAi,
    DeepSeek,
    Grok,
    Groq,
}

pub const ALL_PROVIDERS: [ProviderId; 6] =
    [ProviderId::Gemini, ProviderId::Anthropic, ProviderId::OpenAi, ProviderId::DeepSeek, ProviderId::Grok, ProviderId::Groq];

impl ProviderId {
    pub fn as_str(self) -> &'static str {
        match self {
            ProviderId::Gemini => "gemini",
            ProviderId::Anthropic => "anthropic",
            ProviderId::OpenAi => "openai",
            ProviderId::DeepSeek => "deepseek",
            ProviderId::Grok => "grok",
            ProviderId::Groq => "groq",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        ALL_PROVIDERS.into_iter().find(|p| p.as_str() == s)
    }

    /// The company name, for messages such as "Anthropic rejected this API key."
    pub fn company(self) -> &'static str {
        match self {
            ProviderId::Gemini => "Google",
            ProviderId::Anthropic => "Anthropic",
            ProviderId::OpenAi => "OpenAI",
            ProviderId::DeepSeek => "DeepSeek",
            ProviderId::Grok => "xAI",
            ProviderId::Groq => "Groq",
        }
    }

    pub fn info(self) -> ProviderInfo {
        let (name, key_url, key_hint, images, pdf, effort) = match self {
            ProviderId::Gemini => ("Google Gemini", "https://aistudio.google.com/apikey", "AIza…", true, true, true),
            ProviderId::Anthropic => ("Anthropic Claude", "https://console.anthropic.com/settings/keys", "sk-ant-…", true, true, false),
            ProviderId::OpenAi => ("OpenAI", "https://platform.openai.com/api-keys", "sk-…", true, true, true),
            ProviderId::DeepSeek => ("DeepSeek", "https://platform.deepseek.com/api_keys", "sk-…", false, false, false),
            ProviderId::Grok => ("xAI Grok", "https://console.x.ai", "xai-…", true, false, true),
            ProviderId::Groq => ("Groq", "https://console.groq.com/keys", "gsk_…", true, false, true),
        };
        ProviderInfo { id: self, name, company: self.company(), key_url, key_hint, images, pdf, effort }
    }
}

/// What the interface needs to know about a provider.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: ProviderId,
    pub name: &'static str,
    pub company: &'static str,
    /// Where the person creates an API key.
    pub key_url: &'static str,
    pub key_hint: &'static str,
    /// Can the provider's models read images and PDFs sent through its API?
    pub images: bool,
    pub pdf: bool,
    /// Does the Effort setting do anything? It only applies to the models that can reason.
    pub effort: bool,
}

pub fn all_provider_info() -> Vec<ProviderInfo> {
    ALL_PROVIDERS.into_iter().map(ProviderId::info).collect()
}

// ---- the neutral conversation ----------------------------------------------------------------------------------------

/// A request from the model to run one of the tools it was given.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    /// The provider's id for this call, which the result must carry back. Gemini has none, so one is made up.
    pub id: String,
    pub name: String,
    pub args: Value,
}

/// One answer from the model: its text, the tools it wants to run, and anything to echo back with the next request.
#[derive(Debug, Clone)]
pub struct Turn {
    pub text: String,
    /// Provider-specific pieces that must be sent back unchanged with the tool results. Gemini attaches
    /// signatures to its parts, and DeepSeek's reasoning model wants its reasoning returned.
    pub parts: Vec<Value>,
    pub calls: Vec<ToolCall>,
    /// What the provider reported for this request. Empty if it sent nothing.
    pub usage: Usage,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Text(String),
    File { name: String, mime: String, text: Option<String>, data_b64: Option<String> },
    Call(ToolCall),
    Result { id: String, name: String, value: Value },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Msg {
    pub role: Role,
    pub parts: Vec<Part>,
    /// For a model message made from a [`Turn`]: its `parts`, to be echoed unchanged.
    pub raw: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Conversation {
    pub system: String,
    pub messages: Vec<Msg>,
    /// Tool declarations in Gemini's shape (see `studio::declarations`). The other adapters translate them.
    pub tools: Option<Value>,
}

/// A short note of what the agent did in Studio earlier, so it still knows after a restart.
fn steps_note(steps: &[Step]) -> Option<String> {
    let done: Vec<String> = steps
        .iter()
        .filter(|s| s.status != StepStatus::Running)
        .map(|s| match s.status {
            StepStatus::Done => format!("{} {}", s.tool, s.target),
            StepStatus::Denied => format!("{} {} (declined by the user)", s.tool, s.target),
            _ => format!("{} {} (failed)", s.tool, s.target),
        })
        .collect();
    if done.is_empty() { None } else { Some(format!("[Earlier in this chat you used these tools in Roblox Studio: {}]", done.join("; "))) }
}

/// The stored chat as a conversation: attached files go with the first user message, and failed requests are left out.
pub fn conversation_from_chat(chat: &Chat, system: &str) -> Conversation {
    let mut messages: Vec<Msg> = vec![];
    let mut first_user = true;
    for m in chat.messages.iter().filter(|m| !m.error && (!m.text.trim().is_empty() || !m.steps.is_empty())) {
        let mut parts: Vec<Part> = vec![];
        if m.role == Role::User && first_user {
            for f in &chat.files {
                if f.text.is_some() || f.data_b64.is_some() {
                    parts.push(Part::File { name: f.name.clone(), mime: f.mime.clone(), text: f.text.clone(), data_b64: f.data_b64.clone() });
                }
            }
            first_user = false;
        }
        if let Some(note) = steps_note(&m.steps) {
            parts.push(Part::Text(note));
        }
        if !m.text.trim().is_empty() {
            parts.push(Part::Text(m.text.clone()));
        }
        if parts.is_empty() {
            continue;
        }
        messages.push(Msg { role: m.role, parts, raw: vec![] });
    }
    Conversation { system: system.to_string(), messages, tools: None }
}

impl Conversation {
    /// Adds the model's answer, and, if it asked for tools, the results to send back with the next request.
    pub fn push_turn(&mut self, turn: &Turn, results: Vec<(ToolCall, Value)>) {
        let mut parts: Vec<Part> = vec![];
        if !turn.text.is_empty() {
            parts.push(Part::Text(turn.text.clone()));
        }
        parts.extend(turn.calls.iter().cloned().map(Part::Call));
        self.messages.push(Msg { role: Role::Model, parts, raw: turn.parts.clone() });
        if !results.is_empty() {
            let parts = results.into_iter().map(|(c, value)| Part::Result { id: c.id, name: c.name, value }).collect();
            self.messages.push(Msg { role: Role::User, parts, raw: vec![] });
        }
    }
}

// ---- helpers the adapters share --------------------------------------------------------------------------------------

/// The function declarations, flattened out of Gemini's `[{ functionDeclarations: [...] }]` wrapper.
pub fn function_declarations(tools: &Option<Value>) -> Vec<Value> {
    tools
        .as_ref()
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|t| t["functionDeclarations"].as_array().cloned().unwrap_or_default())
        .collect()
}

/// Gemini writes schema types in capitals (`STRING`). Everyone else uses JSON Schema's lower case.
pub fn json_schema(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| match (k.as_str(), x) {
                    ("type", Value::String(s)) => (k.clone(), Value::String(s.to_lowercase())),
                    _ => (k.clone(), json_schema(x)),
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(json_schema).collect()),
        other => other.clone(),
    }
}

/// The schema for a tool with no arguments still has to be an object.
pub fn tool_schema(decl: &Value) -> Value {
    let p = json_schema(&decl["parameters"]);
    if p.is_object() { p } else { json!({ "type": "object", "properties": {} }) }
}

/// How the result of a tool is told to a provider that wants plain text.
pub fn result_text(value: &Value) -> (String, bool) {
    if let Some(e) = value["error"].as_str() {
        return (e.to_string(), true);
    }
    let inner = if value.get("result").is_some() { &value["result"] } else { value };
    (inner.to_string(), false)
}

/// What to say instead of a file the provider can't take, so the model knows it exists.
pub fn file_note(name: &str, why: &str) -> String {
    format!("[Attached file: {name}. {why}]")
}

pub fn text_of_file(name: &str, text: &str) -> String {
    format!("[Attached file: {name}]\n{text}")
}
