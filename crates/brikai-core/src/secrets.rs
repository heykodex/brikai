//! Where the API key lives. The preferred place is the operating system's secure store. The key file in the data
//! folder is only a fallback for computers that have no secure store available.

use std::fmt::Debug;
use std::sync::{Arc, Mutex};

/// A place to keep one secret. Errors are plain text for the person to read.
pub trait Secrets: Send + Sync + Debug {
    /// What to call this place in the interface, such as "macOS Keychain".
    fn name(&self) -> String;
    fn get(&self) -> Result<Option<String>, String>;
    fn set(&self, secret: &str) -> Result<(), String>;
    /// Removing something that isn't there is fine.
    fn delete(&self) -> Result<(), String>;
}

/// Keeps the secret in memory. Used by tests and the preview build, and never writes anything down.
#[derive(Debug, Clone, Default)]
pub struct MemorySecrets {
    inner: Arc<Mutex<MemoryState>>,
}

#[derive(Debug, Default)]
struct MemoryState {
    value: Option<String>,
    unavailable: bool,
}

impl MemorySecrets {
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes every call fail, like a computer with no secure store running.
    pub fn set_unavailable(&self, unavailable: bool) {
        self.inner.lock().unwrap().unavailable = unavailable;
    }

    /// What is stored right now, for tests.
    pub fn peek(&self) -> Option<String> {
        self.inner.lock().unwrap().value.clone()
    }
}

const DOWN: &str = "The secure store is not available.";

impl Secrets for MemorySecrets {
    fn name(&self) -> String {
        "the test secure store".into()
    }
    fn get(&self) -> Result<Option<String>, String> {
        let s = self.inner.lock().unwrap();
        if s.unavailable { Err(DOWN.into()) } else { Ok(s.value.clone()) }
    }
    fn set(&self, secret: &str) -> Result<(), String> {
        let mut s = self.inner.lock().unwrap();
        if s.unavailable {
            return Err(DOWN.into());
        }
        s.value = Some(secret.to_string());
        Ok(())
    }
    fn delete(&self) -> Result<(), String> {
        let mut s = self.inner.lock().unwrap();
        if s.unavailable {
            return Err(DOWN.into());
        }
        s.value = None;
        Ok(())
    }
}

/// The operating system's own store: Windows Credential Manager, macOS Keychain, or the Secret Service on Linux.
#[cfg(feature = "os-keychain")]
#[derive(Debug)]
pub struct Keychain {
    entry: keyring::Entry,
    label: String,
}

#[cfg(feature = "os-keychain")]
impl Keychain {
    pub fn new(service: &str, account: &str, label: &str) -> Result<Self, String> {
        let entry = keyring::Entry::new(service, account).map_err(|e| e.to_string())?;
        Ok(Keychain { entry, label: label.to_string() })
    }
}

#[cfg(feature = "os-keychain")]
impl Secrets for Keychain {
    fn name(&self) -> String {
        self.label.clone()
    }
    fn get(&self) -> Result<Option<String>, String> {
        match self.entry.get_password() {
            Ok(p) => Ok(Some(p)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    fn set(&self, secret: &str) -> Result<(), String> {
        self.entry.set_password(secret).map_err(|e| e.to_string())
    }
    fn delete(&self) -> Result<(), String> {
        match self.entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}
