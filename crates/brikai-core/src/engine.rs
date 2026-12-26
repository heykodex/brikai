use crate::error::{Error, Result};
use crate::gemini::bot_prompt;
use crate::llm::Llm;
use crate::provider::conversation_from_chat;
use crate::usage::UsageRecord;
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
    llm: &Llm,
    chat_id: &str,
    text: &str,
    cancel: &AtomicBool,
    on_delta: &mut (dyn FnMut(&str) + Send),
) -> Result<ChatView> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Error::Invalid("Write a message first.".into()));
    }
    let mut chat = store.load_chat(chat_id)?;
    let provider = chat.provider;
    let key = store.load_key_for(provider)?.ok_or(Error::NoKey)?;

    chat.messages.push(Message { id: uuid::Uuid::new_v4().to_string(), role: Role::User, text: text.to_string(), ts: now_ms(), error: false, steps: vec![] });
    if chat.title == DEFAULT_TITLE {
        chat.title = title_from(text);
    }
    chat.updated = now_ms();
    store.save_chat(&chat)?;

    let bot = store.get_bot(&chat.bot_id);
    let memory = store.list_memory_for(&bot.id);
    let conv = conversation_from_chat(&chat, &bot_prompt(&bot, &memory, false));
    match llm.stream_turn(provider, &key, &chat.model, &conv, chat.effort, cancel, on_delta).await {
        Ok(turn) => {
            if !turn.usage.is_empty() {
                chat.last_usage = Some(turn.usage);
                let _ = store.record_usage(&UsageRecord { ts: now_ms(), bot_id: bot.id.clone(), chat_id: chat.id.clone(), model: chat.model.clone(), provider, studio: false, usage: turn.usage });
            }
            if !turn.text.is_empty() {
                chat.messages.push(Message { id: uuid::Uuid::new_v4().to_string(), role: Role::Model, text: turn.text, ts: now_ms(), error: false, steps: vec![] })
            }
        }
        Err(e) => {
            chat.messages.push(Message { id: uuid::Uuid::new_v4().to_string(), role: Role::Model, text: e.to_string(), ts: now_ms(), error: true, steps: vec![] })
        }
    }
    chat.updated = now_ms();
    store.save_chat(&chat)?;
    Ok(chat.view())
}
