use crate::error::{Error, Result};
use crate::gemini::{build_request, Gemini};
use crate::store::{now_ms, Store};
use crate::types::*;
use std::sync::atomic::AtomicBool;

pub(crate) fn title_from(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or(DEFAULT_TITLE).trim();
    let mut t: String = line.chars().take(48).collect();
    if line.chars().count() > 48 {
        t.push('…');
    }
    t
}

/// Sends one user message and stores both sides of the exchange.
/// A failed request is recorded in the chat as an error message so it is visible and never lost.
pub async fn send_message(
    store: &Store,
    gemini: &Gemini,
    chat_id: &str,
    text: &str,
    cancel: &AtomicBool,
    on_delta: &mut (dyn FnMut(&str) + Send),
) -> Result<ChatView> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Error::Invalid("Write a message first.".into()));
    }
    let key = store.load_key()?.ok_or(Error::NoKey)?;
    let mut chat = store.load_chat(chat_id)?;

    chat.messages.push(Message { id: uuid::Uuid::new_v4().to_string(), role: Role::User, text: text.to_string(), ts: now_ms(), error: false, steps: vec![] });
    if chat.title == DEFAULT_TITLE {
        chat.title = title_from(text);
    }
    chat.updated = now_ms();
    store.save_chat(&chat)?;

    let body = build_request(&chat, &store.list_memory());
    match gemini.stream(&key, &chat.model, &body, cancel, on_delta).await {
        Ok(reply) if reply.is_empty() => {}
        Ok(reply) => {
            chat.messages.push(Message { id: uuid::Uuid::new_v4().to_string(), role: Role::Model, text: reply, ts: now_ms(), error: false, steps: vec![] })
        }
        Err(e) => {
            chat.messages.push(Message { id: uuid::Uuid::new_v4().to_string(), role: Role::Model, text: e.to_string(), ts: now_ms(), error: true, steps: vec![] })
        }
    }
    chat.updated = now_ms();
    store.save_chat(&chat)?;
    Ok(chat.view())
}
