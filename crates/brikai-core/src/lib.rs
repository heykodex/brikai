//! Brik AI core: everything the desktop app does that is not drawing a window.
//! Local storage lives in [`store`], the provider clients in [`gemini`], [`anthropic`] and [`openai`] behind [`llm::Llm`], the chat flow in [`engine`], and the Studio agent in [`studio`].

pub mod anthropic;
pub mod bots;
pub mod context;
pub mod diff;
pub mod engine;
pub mod error;
pub mod files;
pub mod gemini;
pub(crate) mod http;
pub mod llm;
pub mod openai;
pub mod provider;
pub mod secrets;
pub mod store;
pub mod studio;
pub mod types;
pub mod usage;

pub use error::{Error, Result};
pub use gemini::Gemini;
pub use llm::Llm;
pub use provider::{all_provider_info, ProviderId, ProviderInfo, ALL_PROVIDERS};
pub use secrets::{MemorySecrets, Secrets};
pub use context::{ContextFileUse, ContextPart, ContextReport};
pub use store::{KeyStorage, Store};
pub use usage::{DayUsage, UsageGroup, UsageRecord, UsageReport, UsageTotals};
pub use types::*;
