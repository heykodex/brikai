//! Brik AI core: everything the desktop app does that is not drawing a window.
//! Local storage lives in [`store`], the Gemini client in [`gemini`], the chat flow in [`engine`], and the Studio agent in [`studio`].

pub mod bots;
pub mod context;
pub mod diff;
pub mod engine;
pub mod error;
pub mod files;
pub mod gemini;
pub mod secrets;
pub mod store;
pub mod studio;
pub mod types;
pub mod usage;

pub use error::{Error, Result};
pub use gemini::Gemini;
pub use secrets::{MemorySecrets, Secrets};
pub use context::{ContextFileUse, ContextPart, ContextReport};
pub use store::{KeyStorage, Store};
pub use usage::{DayUsage, UsageGroup, UsageRecord, UsageReport, UsageTotals};
pub use types::*;
