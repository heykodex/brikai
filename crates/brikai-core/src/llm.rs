//! One entry point for every provider.

use crate::error::Result;
use crate::gemini::{self, Gemini};
use crate::provider::{Conversation, ProviderId, Turn};
use crate::types::{Effort, ModelInfo};
use crate::{anthropic, http, openai};
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

#[derive(Clone)]
pub struct Llm {
    gemini: Gemini,
    http: reqwest::Client,
    bases: HashMap<ProviderId, String>,
}

impl Default for Llm {
    fn default() -> Self {
        Llm { gemini: Gemini::new(), http: http::client(), bases: HashMap::new() }
    }
}

impl Llm {
    pub fn new() -> Self {
        Self::default()
    }

    /// Points one provider at another address. Tests use this to talk to a local mock server.
    pub fn with_base(mut self, provider: ProviderId, base: &str) -> Self {
        let base = base.trim_end_matches('/').to_string();
        if provider == ProviderId::Gemini {
            self.gemini = Gemini::with_base(&base);
        } else {
            self.bases.insert(provider, base);
        }
        self
    }

    fn base(&self, p: ProviderId) -> String {
        self.bases.get(&p).cloned().unwrap_or_else(|| match p {
            ProviderId::Anthropic => anthropic::DEFAULT_BASE.to_string(),
            ProviderId::Gemini => gemini::DEFAULT_BASE.to_string(),
            other => openai::default_base(other).to_string(),
        })
    }

    /// Lists the provider's chat models. This is also the cheapest way to check that a key works.
    pub async fn list_models(&self, provider: ProviderId, key: &str) -> Result<Vec<ModelInfo>> {
        match provider {
            ProviderId::Gemini => self.gemini.list_models(key).await,
            ProviderId::Anthropic => anthropic::list_models(&self.http, &self.base(provider), key).await,
            p => openai::list_models(&self.http, &self.base(p), p, key).await,
        }
    }

    /// Streams one answer. `on_delta` gets each piece of text as it arrives. When `cancel` turns true the stream
    /// stops and what arrived so far comes back.
    #[allow(clippy::too_many_arguments)]
    pub async fn stream_turn(
        &self,
        provider: ProviderId,
        key: &str,
        model: &str,
        conv: &Conversation,
        effort: Effort,
        cancel: &AtomicBool,
        on_delta: &mut (dyn FnMut(&str) + Send),
    ) -> Result<Turn> {
        match provider {
            ProviderId::Gemini => {
                let body = gemini::encode(conv, model, effort);
                self.gemini.stream_turn(key, model, &body, cancel, on_delta).await
            }
            ProviderId::Anthropic => anthropic::stream_turn(&self.http, &self.base(provider), key, model, conv, cancel, on_delta).await,
            p => openai::stream_turn(&self.http, &self.base(p), p, key, model, conv, effort, cancel, on_delta).await,
        }
    }
}
