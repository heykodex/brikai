//! Anthropic's Messages API (Claude).

use crate::error::{Error, Result};
use crate::gemini::SseParser;
use crate::http::{api_error, check_model, net};
use crate::provider::*;
use crate::types::*;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

pub const DEFAULT_BASE: &str = "https://api.anthropic.com";
const VERSION: &str = "2023-06-01";
/// Room for a whole script to be rewritten in one tool call.
const MAX_TOKENS: u64 = 16000;
const IMAGE_TYPES: &[&str] = &["image/jpeg", "image/png", "image/gif", "image/webp"];

pub async fn list_models(http: &reqwest::Client, base: &str, key: &str) -> Result<Vec<ModelInfo>> {
    let mut out: Vec<ModelInfo> = vec![];
    let mut after: Option<String> = None;
    for _ in 0..5 {
        let mut req = http.get(format!("{base}/v1/models")).header("x-api-key", key).header("anthropic-version", VERSION).query(&[("limit", "100")]);
        if let Some(a) = &after {
            req = req.query(&[("after_id", a.as_str())]);
        }
        let resp = req.send().await.map_err(net)?;
        let status = resp.status();
        let body = resp.text().await.map_err(net)?;
        if !status.is_success() {
            return Err(api_error(ProviderId::Anthropic, status.as_u16(), &body));
        }
        let v: Value = serde_json::from_str(&body)?;
        for m in v["data"].as_array().into_iter().flatten() {
            let Some(id) = m["id"].as_str() else { continue };
            if !out.iter().any(|x| x.id == id) {
                out.push(ModelInfo { id: id.to_string(), name: m["display_name"].as_str().unwrap_or(id).to_string(), input_limit: m["max_input_tokens"].as_u64() });
            }
        }
        after = v["last_id"].as_str().filter(|_| v["has_more"].as_bool() == Some(true)).map(String::from);
        if after.is_none() {
            break;
        }
    }
    // The API lists newest first, which is the order worth keeping.
    Ok(out)
}

pub fn encode(conv: &Conversation, model: &str) -> Value {
    let mut messages: Vec<Value> = vec![];
    for m in &conv.messages {
        let mut blocks: Vec<Value> = vec![];
        for part in &m.parts {
            match part {
                Part::Text(t) if !t.trim().is_empty() => blocks.push(json!({ "type": "text", "text": t })),
                Part::Text(_) => {}
                Part::File { name, mime, text, data_b64 } => match (text, data_b64) {
                    (Some(t), _) => blocks.push(json!({ "type": "text", "text": text_of_file(name, t) })),
                    (None, Some(d)) if IMAGE_TYPES.contains(&mime.as_str()) => {
                        blocks.push(json!({ "type": "image", "source": { "type": "base64", "media_type": mime, "data": d } }))
                    }
                    (None, Some(d)) if mime == "application/pdf" => {
                        blocks.push(json!({ "type": "document", "source": { "type": "base64", "media_type": mime, "data": d } }))
                    }
                    (None, Some(_)) => blocks.push(json!({ "type": "text", "text": file_note(name, "Claude can't read this kind of image, so it was not sent.") })),
                    _ => {}
                },
                Part::Call(c) => blocks.push(json!({ "type": "tool_use", "id": c.id, "name": c.name, "input": c.args })),
                Part::Result { id, value, .. } => {
                    let (text, is_error) = result_text(value);
                    let mut b = json!({ "type": "tool_result", "tool_use_id": id, "content": text });
                    if is_error {
                        b["is_error"] = json!(true);
                    }
                    // Results must come before any other content in the same message.
                    blocks.insert(0, b);
                }
            }
        }
        if blocks.is_empty() {
            continue;
        }
        messages.push(json!({ "role": if m.role == Role::User { "user" } else { "assistant" }, "content": blocks }));
    }
    let mut body = json!({ "model": model, "max_tokens": MAX_TOKENS, "system": conv.system, "messages": messages, "stream": true });
    let decls = function_declarations(&conv.tools);
    if !decls.is_empty() {
        body["tools"] = Value::Array(decls.iter().map(|d| json!({ "name": d["name"], "description": d["description"], "input_schema": tool_schema(d) })).collect());
    }
    body
}

pub async fn stream_turn(
    http: &reqwest::Client,
    base: &str,
    key: &str,
    model: &str,
    conv: &Conversation,
    cancel: &AtomicBool,
    on_delta: &mut (dyn FnMut(&str) + Send),
) -> Result<Turn> {
    check_model(model)?;
    let body = encode(conv, model);
    let resp = http
        .post(format!("{base}/v1/messages"))
        .header("x-api-key", key)
        .header("anthropic-version", VERSION)
        .json(&body)
        .send()
        .await
        .map_err(net)?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.map_err(net)?;
        return Err(api_error(ProviderId::Anthropic, status.as_u16(), &text));
    }

    let mut parser = SseParser::default();
    let mut reply = String::new();
    // Tool calls arrive as a name up front and the arguments as JSON fragments: (index, id, name, json so far).
    let mut calls: Vec<(u64, String, String, String)> = vec![];
    let mut stop: Option<String> = None;
    let mut usage = Usage::default();

    let mut handle = |payload: &str, reply: &mut String, on_delta: &mut (dyn FnMut(&str) + Send)| -> Result<()> {
        let v: Value = serde_json::from_str(payload)?;
        match v["type"].as_str().unwrap_or("") {
            "error" => return Err(Error::Api(v["error"]["message"].as_str().unwrap_or("Anthropic reported an error.").to_string())),
            "message_start" => {
                let u = &v["message"]["usage"];
                // Cached input is still input, and it still fills the context.
                usage.prompt = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"].iter().map(|k| u[*k].as_u64().unwrap_or(0)).sum();
                usage.output = u["output_tokens"].as_u64().unwrap_or(0);
            }
            "content_block_start" => {
                let b = &v["content_block"];
                if b["type"] == "tool_use" {
                    calls.push((v["index"].as_u64().unwrap_or(0), b["id"].as_str().unwrap_or("").to_string(), b["name"].as_str().unwrap_or("").to_string(), String::new()));
                }
            }
            "content_block_delta" => {
                let d = &v["delta"];
                match d["type"].as_str().unwrap_or("") {
                    "text_delta" => {
                        if let Some(t) = d["text"].as_str().filter(|t| !t.is_empty()) {
                            reply.push_str(t);
                            on_delta(t);
                        }
                    }
                    "input_json_delta" => {
                        let idx = v["index"].as_u64().unwrap_or(0);
                        if let (Some(c), Some(j)) = (calls.iter_mut().rev().find(|c| c.0 == idx), d["partial_json"].as_str()) {
                            c.3.push_str(j);
                        }
                    }
                    _ => {}
                }
            }
            "message_delta" => {
                if let Some(s) = v["delta"]["stop_reason"].as_str() {
                    stop = Some(s.to_string());
                }
                if let Some(o) = v["usage"]["output_tokens"].as_u64() {
                    usage.output = o;
                }
            }
            _ => {}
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
            .map(|(_, id, name, args)| ToolCall { id, name, args: if args.trim().is_empty() { json!({}) } else { serde_json::from_str(&args).unwrap_or_else(|_| json!({})) } })
            .collect()
    };
    if !cancelled && !calls.is_empty() && stop.as_deref() == Some("max_tokens") {
        return Err(Error::Api("Claude ran out of room while writing a tool call. Ask for a smaller change.".into()));
    }
    if reply.is_empty() && calls.is_empty() && !cancelled {
        let why = stop.map(|f| format!(" (stop reason: {f})")).unwrap_or_default();
        return Err(Error::Api(format!("The model returned no text{why}.")));
    }
    Ok(Turn { text: reply, parts: vec![], calls, usage })
}
