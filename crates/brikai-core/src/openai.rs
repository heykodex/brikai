//! Chat Completions clients. OpenAI, DeepSeek, xAI Grok and Groq all speak this protocol, so one client serves all four.

use crate::error::{Error, Result};
use crate::gemini::SseParser;
use crate::http::{api_error, check_model, net};
use crate::provider::*;
use crate::types::*;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

pub fn default_base(p: ProviderId) -> &'static str {
    match p {
        ProviderId::OpenAi => "https://api.openai.com/v1",
        ProviderId::DeepSeek => "https://api.deepseek.com",
        ProviderId::Grok => "https://api.x.ai/v1",
        ProviderId::Groq => "https://api.groq.com/openai/v1",
        _ => "",
    }
}

/// Words in a model id that mark models which don't chat (speech, images, embeddings, moderation and so on).
const NOT_FOR_CHAT: &[&str] = &[
    "whisper", "tts", "transcribe", "audio", "realtime", "image", "imagine", "video", "embedding", "embed", "moderation", "dall-e", "guard",
    "orpheus", "playai", "search", "babbage", "davinci", "instruct", "sora", "computer-use", "codex", "diarize",
];

fn is_chat_model(p: ProviderId, id: &str) -> bool {
    if NOT_FOR_CHAT.iter().any(|w| id.contains(w)) {
        return false;
    }
    match p {
        // OpenAI's list also holds fine-tune bases, legacy completions models and more. Keep the chat families.
        ProviderId::OpenAi => id.starts_with("gpt-") || id.starts_with("chatgpt-") || ["o1", "o3", "o4"].iter().any(|o| id == *o || id.starts_with(&format!("{o}-"))),
        _ => true,
    }
}

pub async fn list_models(http: &reqwest::Client, base: &str, p: ProviderId, key: &str) -> Result<Vec<ModelInfo>> {
    let resp = http.get(format!("{base}/models")).bearer_auth(key).send().await.map_err(net)?;
    let status = resp.status();
    let body = resp.text().await.map_err(net)?;
    if !status.is_success() {
        return Err(api_error(p, status.as_u16(), &body));
    }
    let v: Value = serde_json::from_str(&body)?;
    let mut out: Vec<ModelInfo> = vec![];
    for m in v["data"].as_array().into_iter().flatten() {
        let Some(id) = m["id"].as_str() else { continue };
        if !is_chat_model(p, id) || m["active"].as_bool() == Some(false) || out.iter().any(|x| x.id == id) {
            continue;
        }
        out.push(ModelInfo { id: id.to_string(), name: id.to_string(), input_limit: m["context_window"].as_u64() });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// `reasoning_effort` is refused by models that don't reason, so it is only sent to the ones that take it.
fn reasoning_effort(p: ProviderId, model: &str, effort: Effort) -> Option<&'static str> {
    let family = |f: &str| model == f || model.starts_with(&format!("{f}-"));
    let takes = match p {
        ProviderId::OpenAi => family("o1") || family("o3") || family("o4") || model.starts_with("gpt-5"),
        ProviderId::Grok => model.contains("grok-3-mini"),
        ProviderId::Groq => model.contains("gpt-oss"),
        _ => false,
    };
    takes.then_some(match effort {
        Effort::Low => "low",
        Effort::Medium => "medium",
        Effort::High => "high",
    })
}

fn user_content(p: ProviderId, parts: &[Part]) -> Value {
    let info = p.info();
    let mut blocks: Vec<Value> = vec![];
    for part in parts {
        match part {
            Part::Text(t) => blocks.push(json!({ "type": "text", "text": t })),
            Part::File { name, mime, text, data_b64 } => match (text, data_b64) {
                (Some(t), _) => blocks.push(json!({ "type": "text", "text": text_of_file(name, t) })),
                (None, Some(d)) if mime.starts_with("image/") && info.images => {
                    blocks.push(json!({ "type": "image_url", "image_url": { "url": format!("data:{mime};base64,{d}") } }))
                }
                (None, Some(d)) if mime == "application/pdf" && info.pdf => {
                    blocks.push(json!({ "type": "file", "file": { "filename": name, "file_data": format!("data:{mime};base64,{d}") } }))
                }
                (None, Some(_)) => blocks.push(json!({ "type": "text", "text": file_note(name, &format!("{} can't read this kind of file, so it was not sent.", p.info().name)) })),
                _ => {}
            },
            _ => {}
        }
    }
    if blocks.iter().all(|b| b["type"] == "text") {
        // Plain text goes as a string, which every compatible server accepts.
        Value::String(blocks.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n\n"))
    } else {
        Value::Array(blocks)
    }
}

pub fn encode(p: ProviderId, conv: &Conversation, model: &str, effort: Effort) -> Value {
    let mut messages: Vec<Value> = vec![json!({ "role": "system", "content": conv.system })];
    for m in &conv.messages {
        match m.role {
            Role::User => {
                for part in &m.parts {
                    if let Part::Result { id, value, .. } = part {
                        messages.push(json!({ "role": "tool", "tool_call_id": id, "content": result_text(value).0 }));
                    }
                }
                let rest: Vec<Part> = m.parts.iter().filter(|x| !matches!(x, Part::Result { .. })).cloned().collect();
                if !rest.is_empty() {
                    messages.push(json!({ "role": "user", "content": user_content(p, &rest) }));
                }
            }
            Role::Model => {
                let text: String = m.parts.iter().filter_map(|x| if let Part::Text(t) = x { Some(t.as_str()) } else { None }).collect::<Vec<_>>().join("\n\n");
                let calls: Vec<Value> = m
                    .parts
                    .iter()
                    .filter_map(|x| if let Part::Call(c) = x { Some(c) } else { None })
                    .map(|c| json!({ "id": c.id, "type": "function", "function": { "name": c.name, "arguments": c.args.to_string() } }))
                    .collect();
                let mut msg = json!({ "role": "assistant", "content": if text.is_empty() { Value::Null } else { Value::String(text) } });
                if !calls.is_empty() {
                    msg["tool_calls"] = Value::Array(calls);
                }
                if let Some(r) = m.raw.iter().find_map(|r| r["reasoning_content"].as_str()) {
                    msg["reasoning_content"] = Value::String(r.to_string());
                }
                if msg["content"].is_null() && msg.get("tool_calls").is_none() {
                    continue;
                }
                messages.push(msg);
            }
        }
    }
    let mut body = json!({ "model": model, "messages": messages, "stream": true, "stream_options": { "include_usage": true } });
    let decls = function_declarations(&conv.tools);
    if !decls.is_empty() {
        body["tools"] = Value::Array(
            decls.iter().map(|d| json!({ "type": "function", "function": { "name": d["name"], "description": d["description"], "parameters": tool_schema(d) } })).collect(),
        );
    }
    if let Some(e) = reasoning_effort(p, model, effort) {
        body["reasoning_effort"] = json!(e);
    }
    body
}

#[allow(clippy::too_many_arguments)]
pub async fn stream_turn(
    http: &reqwest::Client,
    base: &str,
    p: ProviderId,
    key: &str,
    model: &str,
    conv: &Conversation,
    effort: Effort,
    cancel: &AtomicBool,
    on_delta: &mut (dyn FnMut(&str) + Send),
) -> Result<Turn> {
    check_model(model)?;
    let body = encode(p, conv, model, effort);
    let resp = http.post(format!("{base}/chat/completions")).bearer_auth(key).json(&body).send().await.map_err(net)?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.map_err(net)?;
        return Err(api_error(p, status.as_u16(), &text));
    }

    let mut parser = SseParser::default();
    let mut reply = String::new();
    let mut reasoning = String::new();
    // (id, name, arguments so far), in the order the model started them.
    let mut calls: Vec<(String, String, String)> = vec![];
    let mut finish: Option<String> = None;
    let mut usage = Usage::default();

    let mut handle = |payload: &str, reply: &mut String, on_delta: &mut (dyn FnMut(&str) + Send)| -> Result<()> {
        if payload.trim() == "[DONE]" {
            return Ok(());
        }
        let v: Value = serde_json::from_str(payload)?;
        if let Some(msg) = v["error"]["message"].as_str().or_else(|| v["error"].as_str()) {
            return Err(Error::Api(msg.to_string()));
        }
        // Groq reports usage under `x_groq` on some models.
        let u = if v["usage"].is_object() { &v["usage"] } else { &v["x_groq"]["usage"] };
        if u.is_object() {
            let completion = u["completion_tokens"].as_u64().unwrap_or(0);
            let thought = u["completion_tokens_details"]["reasoning_tokens"].as_u64().unwrap_or(0).min(completion);
            usage = Usage { prompt: u["prompt_tokens"].as_u64().unwrap_or(0), output: completion - thought, thoughts: thought };
        }
        let choice = &v["choices"][0];
        if let Some(f) = choice["finish_reason"].as_str() {
            finish = Some(f.to_string());
        }
        let delta = &choice["delta"];
        if let Some(r) = delta["reasoning_content"].as_str() {
            reasoning.push_str(r);
        }
        if let Some(t) = delta["content"].as_str().filter(|t| !t.is_empty()) {
            reply.push_str(t);
            on_delta(t);
        }
        for tc in delta["tool_calls"].as_array().into_iter().flatten() {
            let i = tc["index"].as_u64().unwrap_or(calls.len().saturating_sub(1) as u64) as usize;
            while calls.len() <= i {
                calls.push((String::new(), String::new(), String::new()));
            }
            if let Some(id) = tc["id"].as_str().filter(|s| !s.is_empty()) {
                calls[i].0 = id.to_string();
            }
            if let Some(n) = tc["function"]["name"].as_str() {
                calls[i].1.push_str(n);
            }
            if let Some(a) = tc["function"]["arguments"].as_str() {
                calls[i].2.push_str(a);
            }
        }
        Ok(())
    };

    let mut stream = resp.bytes_stream();
    let mut cancelled = false;
    while let Some(chunk) = stream.next().await {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let bytes = chunk.map_err(net)?;
        for payload in parser.push(&bytes) {
            handle(&payload, &mut reply, on_delta)?;
        }
    }
    if !cancelled {
        if let Some(payload) = parser.finish() {
            handle(&payload, &mut reply, on_delta)?;
        }
    }

    let calls: Vec<ToolCall> = if cancelled {
        vec![]
    } else {
        calls
            .into_iter()
            .enumerate()
            .filter(|(_, c)| !c.1.is_empty())
            .map(|(i, (id, name, args))| ToolCall {
                id: if id.is_empty() { format!("call_{i}") } else { id },
                name,
                args: if args.trim().is_empty() { json!({}) } else { serde_json::from_str(&args).unwrap_or_else(|_| json!({})) },
            })
            .collect()
    };
    if !cancelled && !calls.is_empty() && finish.as_deref() == Some("length") {
        return Err(Error::Api("The model ran out of room while writing a tool call. Ask for a smaller change.".into()));
    }
    if reply.is_empty() && calls.is_empty() && !cancelled {
        let why = finish.map(|f| format!(" (finish reason: {f})")).unwrap_or_default();
        return Err(Error::Api(format!("The model returned no text{why}.")));
    }
    let parts = if reasoning.is_empty() || calls.is_empty() { vec![] } else { vec![json!({ "reasoning_content": reasoning })] };
    Ok(Turn { text: reply, parts, calls, usage })
}
