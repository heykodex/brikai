//! Brik AI core: everything the desktop app does that is not drawing a window.
//! Local storage lives in [`store`], the Gemini client in [`gemini`], and the chat flow in [`engine`].

pub mod engine;
pub mod error;
pub mod files;
pub mod gemini;
pub mod store;
pub mod types;

pub use error::{Error, Result};
pub use gemini::Gemini;
pub use store::Store;
pub use types::*;
