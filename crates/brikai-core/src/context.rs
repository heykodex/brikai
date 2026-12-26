//! Context usage: what a chat sends to the model each time, so the person can see how full it is.
//! The parts are estimates (about four characters to a token). The provider's own count for the last request is exact
//! and is carried on the chat as `last_usage`.

use crate::error::Result;
use crate::gemini::bot_prompt;
use crate::store::Store;
use crate::studio::declarations;
use crate::types::*;
use serde::Serialize;

fn tokens_of(text: &str) -> u64 {
    (text.chars().count() as u64).div_ceil(4)
}

/// Images and PDFs are counted by the provider in tiles and pages, which we can't see. These are rough.
const IMAGE_TOKENS: u64 = 1_000;
const PDF_TOKENS_PER_60KB: u64 = 258;

fn file_tokens(f: &ContextFile) -> u64 {
    match (&f.text, f.mime.as_str()) {
        (Some(t), _) => tokens_of(t) + tokens_of(&f.name) + 4,
        (None, "application/pdf") => PDF_TOKENS_PER_60KB * f.size.div_ceil(60_000).max(1),
        (None, _) => IMAGE_TOKENS,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextPart {
    /// `instructions`, `memory`, `tools`, `files` or `conversation`.
    pub kind: &'static str,
    pub label: String,
    pub tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextFileUse {
    pub name: String,
    pub tokens: u64,
    /// True when the number is a rough guess because the file is an image or a PDF.
    pub rough: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextReport {
    pub chat_id: String,
    pub title: String,
    pub bot_id: String,
    pub bot_name: String,
    pub provider: crate::provider::ProviderId,
    pub model: String,
    pub studio: bool,
    pub parts: Vec<ContextPart>,
    pub files: Vec<ContextFileUse>,
    /// The estimated size of the next request.
    pub estimated: u64,
    /// What the provider counted for the most recent request in this chat, if there has been one.
    pub last_usage: Option<Usage>,
    pub messages: u64,
}

impl Store {
    pub fn context_report(&self, chat_id: &str) -> Result<ContextReport> {
        let chat = self.load_chat(chat_id)?;
        let bot = self.get_bot(&chat.bot_id);
        let memory = self.list_memory_for(&bot.id);

        let with_memory = if chat.studio { crate::studio::studio_prompt_for(Some(&bot), &memory) } else { bot_prompt(&bot, &memory, false) };
        let without = if chat.studio { crate::studio::studio_prompt_for(Some(&bot), &[]) } else { bot_prompt(&bot, &[], false) };
        let instructions = tokens_of(&without);
        let memory_tokens = tokens_of(&with_memory).saturating_sub(instructions);

        let convo: u64 = chat
            .messages
            .iter()
            .filter(|m| !m.error)
            .map(|m| tokens_of(&m.text) + if m.steps.is_empty() { 0 } else { 20 + 12 * m.steps.len() as u64 })
            .sum();
        let files: Vec<ContextFileUse> = chat
            .files
            .iter()
            .map(|f| ContextFileUse { name: f.name.clone(), tokens: file_tokens(f), rough: f.text.is_none() })
            .collect();
        let file_total: u64 = files.iter().map(|f| f.tokens).sum();

        let mut parts = vec![ContextPart { kind: "instructions", label: "Instructions".into(), tokens: instructions }];
        parts.push(ContextPart { kind: "memory", label: format!("{}'s memory", bot.name), tokens: memory_tokens });
        if chat.studio {
            parts.push(ContextPart { kind: "tools", label: "Studio tools".into(), tokens: tokens_of(&declarations().to_string()) });
        }
        parts.push(ContextPart { kind: "files", label: "Files".into(), tokens: file_total });
        parts.push(ContextPart { kind: "conversation", label: "Conversation".into(), tokens: convo });
        let estimated = parts.iter().map(|p| p.tokens).sum();

        Ok(ContextReport {
            chat_id: chat.id,
            title: chat.title,
            bot_id: bot.id,
            bot_name: bot.name,
            provider: chat.provider,
            model: chat.model,
            studio: chat.studio,
            parts,
            files,
            estimated,
            last_usage: chat.last_usage,
            messages: chat.messages.iter().filter(|m| !m.error).count() as u64,
        })
    }
}
