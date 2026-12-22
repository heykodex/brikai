use crate::error::{Error, Result};
use crate::types::*;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const DEFAULT_BASE: &str = "https://generativelanguage.googleapis.com";

/// Words that mark Gemini models which do not chat (speech, images, embeddings and so on).
const NOT_FOR_CHAT: &[&str] = &["tts", "image", "embedding", "live", "audio", "computer-use", "robotics", "learnlm", "aqa"];

#[derive(Clone)]
pub struct Gemini {
    http: reqwest::Client,
    base: String,
}

impl Default for Gemini {
    fn default() -> Self {
        Self::with_base(DEFAULT_BASE)
    }
}

fn net(e: reqwest::Error) -> Error {
    Error::Network(e.without_url().to_string())
}

fn api_error(status: u16, body: &str) -> Error {
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
        .unwrap_or_else(|| body.chars().take(200).collect());
    match status {
        400 if message.to_lowercase().contains("api key") => Error::InvalidKey(message),
        401 | 403 => Error::InvalidKey(message),
        429 => Error::Api(format!("Google says you've hit a rate limit or quota. {message}")),
        _ => Error::Api(format!("Gemini returned an error ({status}). {message}")),
    }
}

impl Gemini {
    pub fn new() -> Self {
        Self::default()
    }

    /// `base` exists so tests can point the client at a local mock server.
    pub fn with_base(base: &str) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(120))
            .build()
            .expect("HTTP client");
        Gemini { http, base: base.trim_end_matches('/').to_string() }
    }

    /// Lists chat-capable Gemini models. Also the cheapest way to check that a key works.
    /// The key travels in a header, never in the URL.
    pub async fn list_models(&self, key: &str) -> Result<Vec<ModelInfo>> {
        let mut out: Vec<ModelInfo> = vec![];
        let mut token: Option<String> = None;
        for _ in 0..5 {
            let mut req = self.http.get(format!("{}/v1beta/models", self.base)).header("x-goog-api-key", key).query(&[("pageSize", "200")]);
            if let Some(t) = &token {
                req = req.query(&[("pageToken", t.as_str())]);
            }
            let resp = req.send().await.map_err(net)?;
            let status = resp.status();
            let body = resp.text().await.map_err(net)?;
            if !status.is_success() {
                return Err(api_error(status.as_u16(), &body));
            }
            let v: Value = serde_json::from_str(&body)?;
            for m in v["models"].as_array().into_iter().flatten() {
                let Some(id) = m["name"].as_str().and_then(|n| n.strip_prefix("models/")) else { continue };
                let can_chat = m["supportedGenerationMethods"].as_array().is_some_and(|a| a.iter().any(|x| x == "generateContent"));
                if !can_chat || !id.starts_with("gemini") || NOT_FOR_CHAT.iter().any(|w| id.contains(w)) {
                    continue;
                }
                let name = m["displayName"].as_str().unwrap_or(id).to_string();
                if !out.iter().any(|x| x.id == id) {
                    out.push(ModelInfo { id: id.to_string(), name, input_limit: m["inputTokenLimit"].as_u64() });
                }
            }
            token = v["nextPageToken"].as_str().filter(|s| !s.is_empty()).map(String::from);
            if token.is_none() {
                break;
            }
        }
        out.sort_by(|a, b| b.id.cmp(&a.id));
        Ok(out)
    }

    /// Streams a reply. `on_delta` receives each piece of text as it arrives. When `cancel` becomes true
    /// the stream stops and the text received so far is returned.
    pub async fn stream(
        &self,
        key: &str,
        model: &str,
        body: &Value,
        cancel: &AtomicBool,
        on_delta: &mut (dyn FnMut(&str) + Send),
    ) -> Result<String> {
        Ok(self.stream_turn(key, model, body, cancel, on_delta).await?.text)
    }

    /// Like `stream`, but also returns any tool calls the model made and the raw parts of its answer.
    /// The raw parts must be sent back unchanged with the tool results, because newer models attach
    /// signatures to them.
    pub async fn stream_turn(
        &self,
        key: &str,
        model: &str,
        body: &Value,
        cancel: &AtomicBool,
        on_delta: &mut (dyn FnMut(&str) + Send),
    ) -> Result<Turn> {
        if model.is_empty() || !model.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_') {
            return Err(Error::Invalid("Pick a model first.".into()));
        }
        let resp = self
            .http
            .post(format!("{}/v1beta/models/{}:streamGenerateContent", self.base, model))
            .query(&[("alt", "sse")])
            .header("x-goog-api-key", key)
            .json(body)
            .send()
            .await
            .map_err(net)?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.map_err(net)?;
            return Err(api_error(status.as_u16(), &text));
        }

        let mut parser = SseParser::default();
        let mut reply = String::new();
        let mut raw_parts: Vec<Value> = vec![];
        let mut calls: Vec<ToolCall> = vec![];
        let mut finish: Option<String> = None;
        let mut usage = Usage::default();
        let mut stream = resp.bytes_stream();
        let mut handle = |payload: &str, reply: &mut String, on_delta: &mut (dyn FnMut(&str) + Send)| -> Result<()> {
            let raw_parts = &mut raw_parts;
            let calls = &mut calls;
            let usage = &mut usage;
            let v: Value = serde_json::from_str(payload)?;
            if let Some(msg) = v["error"]["message"].as_str() {
                return Err(Error::Api(msg.to_string()));
            }
            if v["candidates"].as_array().is_none_or(|c| c.is_empty()) {
                if let Some(reason) = v["promptFeedback"]["blockReason"].as_str() {
                    return Err(Error::Api(format!("Google blocked this request ({reason}). Try rephrasing it.")));
                }
            }
            // Google repeats the running totals in each chunk, so the last one wins.
            let um = &v["usageMetadata"];
            if um.is_object() {
                let n = |k: &str| um[k].as_u64();
                if let Some(p) = n("promptTokenCount") {
                    usage.prompt = p;
                }
                if let Some(c) = n("candidatesTokenCount") {
                    usage.output = c;
                }
                if let Some(t) = n("thoughtsTokenCount") {
                    usage.thoughts = t;
                }
            }
            let cand = &v["candidates"][0];
            if let Some(f) = cand["finishReason"].as_str() {
                finish = Some(f.to_string());
            }
            let mut piece = String::new();
            for part in cand["content"]["parts"].as_array().into_iter().flatten() {
                if let Some(fc) = part.get("functionCall") {
                    calls.push(ToolCall { name: fc["name"].as_str().unwrap_or_default().to_string(), args: fc["args"].clone() });
                    raw_parts.push(part.clone());
                    continue;
                }
                if part["thought"].as_bool() == Some(true) {
                    continue;
                }
                if let Some(t) = part["text"].as_str() {
                    piece.push_str(t);
                    raw_parts.push(part.clone());
                }
            }
            if !piece.is_empty() {
                reply.push_str(&piece);
                on_delta(&piece);
            }
            Ok(())
        };

        while let Some(chunk) = stream.next().await {
            if cancel.load(Ordering::Relaxed) {
                return Ok(Turn { text: reply, parts: raw_parts, calls, usage });
            }
            let bytes = chunk.map_err(net)?;
            for payload in parser.push(&bytes) {
                handle(&payload, &mut reply, on_delta)?;
            }
        }
        if let Some(payload) = parser.finish() {
            handle(&payload, &mut reply, on_delta)?;
        }
        if reply.is_empty() && calls.is_empty() && !cancel.load(Ordering::Relaxed) {
            let why = finish.map(|f| format!(" (finish reason: {f})")).unwrap_or_default();
            return Err(Error::Api(format!("The model returned no text{why}.")));
        }
        Ok(Turn { text: reply, parts: raw_parts, calls, usage })
    }
}

/// A request from the model to run one of the tools it was given.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub name: String,
    pub args: Value,
}

/// One answer from the model: its text, the tools it wants to run, and its raw parts for the next request.
#[derive(Debug, Clone)]
pub struct Turn {
    pub text: String,
    pub parts: Vec<Value>,
    pub calls: Vec<ToolCall>,
    /// What Google reported for this request. Empty if it sent nothing.
    pub usage: Usage,
}

/// Reads Server-Sent Events from arbitrary byte chunks. Gemini sends one JSON object per `data:` line.
#[derive(Default)]
pub struct SseParser {
    buf: Vec<u8>,
}

impl SseParser {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(bytes);
        let mut out = vec![];
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=pos).collect();
            if let Some(p) = Self::payload(&line) {
                out.push(p);
            }
        }
        out
    }

    pub fn finish(&mut self) -> Option<String> {
        let line = std::mem::take(&mut self.buf);
        Self::payload(&line)
    }

    fn payload(line: &[u8]) -> Option<String> {
        let s = String::from_utf8_lossy(line);
        let s = s.trim_end_matches(['\r', '\n']);
        let rest = s.strip_prefix("data:")?;
        let rest = rest.strip_prefix(' ').unwrap_or(rest);
        if rest.is_empty() { None } else { Some(rest.to_string()) }
    }
}

// ---- request building ------------------------------------------------------------------------------------------------

pub fn thinking_config(model: &str, effort: Effort) -> Option<Value> {
    if model.contains("gemini-3") {
        // Gemini 3 exposes thinking levels rather than token budgets.
        Some(json!({ "thinkingLevel": if effort == Effort::Low { "low" } else { "high" } }))
    } else if model.contains("gemini-2.5") {
        let budget = match effort {
            Effort::Low => 1024,
            Effort::Medium => 8192,
            Effort::High => 24576,
        };
        Some(json!({ "thinkingBudget": budget }))
    } else {
        None
    }
}

pub fn system_prompt(memory: &[MemoryItem]) -> String {
    prompt(memory, false)
}

/// The same prompt for Brik Studio chats, where the model can use tools instead of handing code to the user.
pub fn studio_system_prompt(memory: &[MemoryItem]) -> String {
    prompt(memory, true)
}

/// The prompt for a bot. Kodex gets the plain prompt. Other bots are told their name and speciality.
pub fn bot_prompt(bot: &Bot, memory: &[MemoryItem], studio: bool) -> String {
    prompt_for(Some(bot), memory, studio)
}

fn prompt(memory: &[MemoryItem], studio: bool) -> String {
    prompt_for(None, memory, studio)
}

fn prompt_for(bot: Option<&Bot>, memory: &[MemoryItem], studio: bool) -> String {
    let mut s = String::from(
        "You are Brik AI, a development assistant for Roblox creators. You are strong at Luau, Roblox Studio, \
         the Roblox engine services and APIs, and game architecture. Be precise and concise, explain your \
         reasoning briefly, and put code in fenced code blocks with a language tag.",
    );
    if !studio {
        s.push_str(
            " In this app you cannot edit the user's Roblox Studio project directly, so give code the user can \
             copy into Studio, and say which script it belongs in.",
        );
    }
    if let Some(b) = bot.filter(|b| !b.builtin) {
        s.push_str(&format!("\n\nYou are {}, a bot the user made for their own use.", b.name));
        if !b.speciality.trim().is_empty() {
            s.push_str(&format!(
                " Your speciality, in the user's words:\n{}\nFocus on this work. If a request is clearly outside it, say so in one sentence and help only as far as makes sense.",
                b.speciality.trim()
            ));
        }
    }
    if !memory.is_empty() {
        s.push_str("\n\nThe user asked you to remember these things. Use them when relevant:\n");
        for m in memory {
            s.push_str("- ");
            s.push_str(&m.text);
            s.push('\n');
        }
    }
    s
}

fn file_parts(files: &[ContextFile]) -> Vec<Value> {
    files
        .iter()
        .filter_map(|f| match (&f.text, &f.data_b64) {
            (Some(t), _) => Some(json!({ "text": format!("[Attached file: {}]\n{}", f.name, t) })),
            (None, Some(d)) => Some(json!({ "inlineData": { "mimeType": f.mime, "data": d } })),
            _ => None,
        })
        .collect()
}

/// Builds the request body: system prompt with memory, attached files, then the conversation so far.
pub fn build_request(chat: &Chat, memory: &[MemoryItem]) -> Value {
    build_request_with(chat, memory, &system_prompt(memory))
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

pub fn build_request_with(chat: &Chat, memory: &[MemoryItem], system: &str) -> Value {
    let _ = memory;
    let mut contents: Vec<Value> = vec![];
    let mut first_user = true;
    for m in chat.messages.iter().filter(|m| !m.error && (!m.text.trim().is_empty() || !m.steps.is_empty())) {
        let mut parts: Vec<Value> = vec![];
        if m.role == Role::User && first_user {
            parts.extend(file_parts(&chat.files));
            first_user = false;
        }
        if let Some(note) = steps_note(&m.steps) {
            parts.push(json!({ "text": note }));
        }
        if !m.text.trim().is_empty() {
            parts.push(json!({ "text": m.text }));
        }
        if parts.is_empty() {
            continue;
        }
        contents.push(json!({ "role": if m.role == Role::User { "user" } else { "model" }, "parts": parts }));
    }
    let mut body = json!({
        "systemInstruction": { "parts": [{ "text": system }] },
        "contents": contents,
    });
    if let Some(t) = thinking_config(&chat.model, chat.effort) {
        body["generationConfig"] = json!({ "thinkingConfig": t });
    }
    body
}
