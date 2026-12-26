use crate::error::{Error, Result};
use crate::files::{self, Content};
use crate::provider::ProviderId;
use crate::secrets::Secrets;
use crate::types::*;
use base64::Engine as _;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Everything Brik AI remembers lives in one folder on this computer. Nothing here is ever uploaded.
#[derive(Debug, Clone)]
pub struct Store {
    pub(crate) root: PathBuf,
    /// The operating system's secure store for each provider's key, when there is one. Without it the key is kept in a private file.
    secrets: HashMap<ProviderId, Arc<dyn Secrets>>,
    /// Why a key had to go in a file instead of the secure store, if that happened.
    fallback: Arc<Mutex<HashMap<ProviderId, String>>>,
}

/// Where the API key is kept right now.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyStorage {
    /// `keychain`, `file` or `none`.
    pub kind: &'static str,
    /// A name for the place, such as "macOS Keychain" or "a private file in the data folder".
    pub place: String,
    /// Why the secure store wasn't used, when the key is in a file because of a problem.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Store {
    /// Opens the folder with the key kept in a private file. Use `open_with` to use a secure store.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        Self::open_inner(root.into(), None)
    }

    /// Opens the folder with the Gemini key kept in `secrets`, falling back to a private file if it isn't available.
    /// Other providers keep their keys in files unless you add a secure store for them with `with_secrets`.
    pub fn open_with(root: impl Into<PathBuf>, secrets: Arc<dyn Secrets>) -> Result<Self> {
        Ok(Self::open_inner(root.into(), None)?.with_secrets(ProviderId::Gemini, secrets))
    }

    /// Keeps `provider`'s key in `secrets`.
    pub fn with_secrets(mut self, provider: ProviderId, secrets: Arc<dyn Secrets>) -> Self {
        self.secrets.insert(provider, secrets);
        self
    }

    fn open_inner(root: PathBuf, secrets: Option<Arc<dyn Secrets>>) -> Result<Self> {
        fs::create_dir_all(root.join("chats"))?;
        // Before bots existed there was one memory for the whole app. It now belongs to Kodex.
        let old = root.join("memory.json");
        let kodex = root.join("memory").join(format!("{KODEX_ID}.json"));
        if old.is_file() && !kodex.exists() {
            fs::create_dir_all(root.join("memory"))?;
            fs::rename(&old, &kodex)?;
        }
        let mut map = HashMap::new();
        if let Some(sec) = secrets {
            map.insert(ProviderId::Gemini, sec);
        }
        Ok(Store { root, secrets: map, fallback: Arc::new(Mutex::new(HashMap::new())) })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn write_atomic(path: &Path, data: &[u8], private: bool) -> Result<()> {
        let tmp = path.with_extension("tmp");
        {
            let mut opts = OpenOptions::new();
            opts.write(true).create(true).truncate(true);
            #[cfg(unix)]
            if private {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let _ = private;
            let mut f = opts.open(&tmp)?;
            f.write_all(data)?;
            f.sync_all()?;
        }
        fs::rename(&tmp, path)?;
        Ok(())
    }

    // ---- API keys ------------------------------------------------------------------------------------------------
    // Each provider has its own key, kept in its own secure-store entry (or its own private file as a fallback).

    fn key_path(&self, p: ProviderId) -> PathBuf {
        // Gemini keeps the name older versions used, so an old key is still found.
        match p {
            ProviderId::Gemini => self.root.join("api_key"),
            other => self.root.join(format!("api_key.{}", other.as_str())),
        }
    }

    fn file_key(&self, p: ProviderId) -> Result<Option<String>> {
        match fs::read_to_string(self.key_path(p)) {
            Ok(s) => Ok(Some(s.trim().to_string()).filter(|s| !s.is_empty())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Overwrites the key file before deleting it.
    fn shred_key_file(&self, p: ProviderId) -> Result<()> {
        let path = self.key_path(p);
        if let Ok(meta) = fs::metadata(&path) {
            let _ = Self::write_atomic(&path, &vec![b'0'; meta.len() as usize], true);
        }
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    fn note_fallback(&self, p: ProviderId, why: Option<String>) {
        let mut m = self.fallback.lock().unwrap();
        match why {
            Some(w) => m.insert(p, w),
            None => m.remove(&p),
        };
    }

    fn unavailable(sec: &dyn Secrets, why: &str) -> String {
        format!("{} isn't available on this computer ({why}), so the key is kept in a private file instead.", sec.name())
    }

    /// Puts the key in the secure store and checks it can be read back.
    fn store_secret(sec: &dyn Secrets, key: &str) -> std::result::Result<(), String> {
        sec.set(key)?;
        match sec.get()? {
            Some(k) if k == key => Ok(()),
            _ => Err("it didn't keep the key".into()),
        }
    }

    /// Where `p`'s key is kept, so the interface can say so honestly.
    pub fn key_storage_for(&self, p: ProviderId) -> KeyStorage {
        let file = self.key_path(p).is_file();
        if let Some(sec) = self.secrets.get(&p) {
            if !file && matches!(sec.get(), Ok(Some(_))) {
                return KeyStorage { kind: "keychain", place: sec.name(), note: None };
            }
        }
        if file {
            let note = self.fallback.lock().unwrap().get(&p).cloned();
            return KeyStorage { kind: "file", place: "a private file in the app's data folder".into(), note };
        }
        KeyStorage { kind: "none", place: String::new(), note: None }
    }

    pub fn has_key_for(&self, p: ProviderId) -> bool {
        self.key_storage_for(p).kind != "none"
    }

    /// The providers that have a key saved, in the order the interface lists them.
    pub fn providers_with_keys(&self) -> Vec<ProviderId> {
        crate::provider::ALL_PROVIDERS.into_iter().filter(|p| self.has_key_for(*p)).collect()
    }

    pub fn load_key_for(&self, p: ProviderId) -> Result<Option<String>> {
        if let Some(sec) = self.secrets.get(&p) {
            match sec.get() {
                Ok(Some(k)) => return Ok(Some(k)),
                Ok(None) => {
                    // A key saved by an older version sits in a file. Move it into the secure store.
                    let Some(k) = self.file_key(p)? else { return Ok(None) };
                    match Self::store_secret(sec.as_ref(), &k) {
                        Ok(()) => {
                            self.shred_key_file(p)?;
                            self.note_fallback(p, None);
                        }
                        Err(why) => self.note_fallback(p, Some(Self::unavailable(sec.as_ref(), &why))),
                    }
                    return Ok(Some(k));
                }
                Err(why) => self.note_fallback(p, Some(Self::unavailable(sec.as_ref(), &why))),
            }
        }
        self.file_key(p)
    }

    /// Kept in the operating system's secure store when there is one. Otherwise in a file that only the current
    /// user can read (mode 0600 on macOS and Linux).
    pub fn save_key_for(&self, p: ProviderId, key: &str) -> Result<()> {
        let key = key.trim();
        if key.is_empty() || key.len() > 512 || key.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(Error::Invalid("That doesn't look like an API key.".into()));
        }
        if let Some(sec) = self.secrets.get(&p) {
            match Self::store_secret(sec.as_ref(), key) {
                Ok(()) => {
                    self.shred_key_file(p)?;
                    self.note_fallback(p, None);
                    return Ok(());
                }
                Err(why) => self.note_fallback(p, Some(Self::unavailable(sec.as_ref(), &why))),
            }
        }
        Self::write_atomic(&self.key_path(p), key.as_bytes(), true)
    }

    /// Removes `p`'s key everywhere: from the secure store and from the key file, which is overwritten first.
    pub fn reset_key_for(&self, p: ProviderId) -> Result<()> {
        let mut failed: Option<String> = None;
        if let Some(sec) = self.secrets.get(&p) {
            if let Err(e) = sec.delete() {
                failed = Some(e);
            }
        }
        self.shred_key_file(p)?;
        if let (Some(sec), Some(e)) = (self.secrets.get(&p), failed) {
            // Only an error if the key is still there.
            if !matches!(sec.get(), Ok(None)) {
                return Err(Error::Invalid(format!("Couldn't remove the key from {}: {e}", sec.name())));
            }
        }
        self.note_fallback(p, None);
        Ok(())
    }

    /// Removes every provider's key.
    pub fn reset_all_keys(&self) -> Result<()> {
        for p in crate::provider::ALL_PROVIDERS {
            self.reset_key_for(p)?;
        }
        Ok(())
    }

    // The Gemini-only forms below are what the app used before it had other providers.

    pub fn has_key(&self) -> bool {
        self.has_key_for(ProviderId::Gemini)
    }
    pub fn key_storage(&self) -> KeyStorage {
        self.key_storage_for(ProviderId::Gemini)
    }
    pub fn load_key(&self) -> Result<Option<String>> {
        self.load_key_for(ProviderId::Gemini)
    }
    pub fn save_key(&self, key: &str) -> Result<()> {
        self.save_key_for(ProviderId::Gemini, key)
    }
    pub fn reset_key(&self) -> Result<()> {
        self.reset_key_for(ProviderId::Gemini)
    }

    // ---- settings ------------------------------------------------------------------------------------------------

    pub fn load_settings(&self) -> Settings {
        fs::read(self.root.join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        Self::write_atomic(&self.root.join("settings.json"), &serde_json::to_vec_pretty(s)?, false)
    }

    // ---- chats ---------------------------------------------------------------------------------------------------

    fn chat_path(&self, id: &str) -> Result<PathBuf> {
        if !valid_id(id) {
            return Err(Error::NotFound);
        }
        Ok(self.root.join("chats").join(format!("{id}.json")))
    }

    pub fn create_chat(&self, model: &str, effort: Effort) -> Result<Chat> {
        self.create_chat_in(model, effort, false)
    }

    pub fn create_chat_in(&self, model: &str, effort: Effort, studio: bool) -> Result<Chat> {
        self.create_chat_for(KODEX_ID, model, effort, studio)
    }

    /// Starts a chat that belongs to `bot_id`. An unknown bot is an error, so a chat never points at nothing.
    pub fn create_chat_for(&self, bot_id: &str, model: &str, effort: Effort, studio: bool) -> Result<Chat> {
        self.create_chat_with(bot_id, self.load_settings().provider, model, effort, studio)
    }

    /// The same, answered by `provider`.
    pub fn create_chat_with(&self, bot_id: &str, provider: ProviderId, model: &str, effort: Effort, studio: bool) -> Result<Chat> {
        if !self.list_bots().iter().any(|b| b.id == bot_id) {
            return Err(Error::Invalid("That bot doesn't exist any more.".into()));
        }
        let now = now_ms();
        let chat = Chat {
            id: uuid::Uuid::new_v4().to_string(),
            title: DEFAULT_TITLE.to_string(),
            created: now,
            updated: now,
            model: model.to_string(),
            effort,
            messages: vec![],
            files: vec![],
            studio,
            bot_id: bot_id.to_string(),
            provider,
            last_usage: None,
        };
        self.save_chat(&chat)?;
        Ok(chat)
    }

    pub fn save_chat(&self, chat: &Chat) -> Result<()> {
        Self::write_atomic(&self.chat_path(&chat.id)?, &serde_json::to_vec(chat)?, false)
    }

    pub fn load_chat(&self, id: &str) -> Result<Chat> {
        match fs::read(self.chat_path(id)?) {
            Ok(b) => Ok(serde_json::from_slice(&b)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Error::NotFound),
            Err(e) => Err(e.into()),
        }
    }

    pub fn delete_chat(&self, id: &str) -> Result<()> {
        match fs::remove_file(self.chat_path(id)?) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn rename_chat(&self, id: &str, title: &str) -> Result<Chat> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Error::Invalid("A chat needs a title.".into()));
        }
        let mut chat = self.load_chat(id)?;
        chat.title = title.chars().take(80).collect();
        self.save_chat(&chat)?;
        Ok(chat)
    }

    pub(crate) fn all_chats(&self) -> Vec<Chat> {
        let Ok(rd) = fs::read_dir(self.root.join("chats")) else { return vec![] };
        rd.filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| fs::read(e.path()).ok())
            .filter_map(|b| serde_json::from_slice::<Chat>(&b).ok())
            .collect()
    }

    /// Newest first. Chats that fail to parse are skipped so one damaged file never hides the rest.
    pub fn list_chats(&self) -> Vec<ChatSummary> {
        let mut v: Vec<ChatSummary> =
            self.all_chats().into_iter().map(|c| ChatSummary { id: c.id, title: c.title, updated: c.updated, studio: c.studio, bot_id: c.bot_id }).collect();
        v.sort_by(|a, b| b.updated.cmp(&a.updated));
        v
    }

    pub fn set_chat_options(&self, id: &str, model: &str, effort: Effort) -> Result<Chat> {
        let provider = self.load_chat(id)?.provider;
        self.set_chat_provider_options(id, provider, model, effort)
    }

    /// Picks who answers this chat and with which model. The choice is remembered for new chats.
    pub fn set_chat_provider_options(&self, id: &str, provider: ProviderId, model: &str, effort: Effort) -> Result<Chat> {
        let mut chat = self.load_chat(id)?;
        chat.provider = provider;
        chat.model = model.to_string();
        chat.effort = effort;
        self.save_chat(&chat)?;
        let mut s = self.load_settings();
        s.provider = provider;
        s.model = Some(model.to_string());
        s.effort = effort;
        self.save_settings(&s)?;
        Ok(chat)
    }

    pub fn search(&self, query: &str) -> Vec<SearchHit> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return vec![];
        }
        let mut hits: Vec<SearchHit> = vec![];
        for chat in self.all_chats() {
            let in_title = chat.title.to_lowercase().contains(&q);
            let found = chat.messages.iter().find(|m| !m.error && m.text.to_lowercase().contains(&q));
            if !in_title && found.is_none() {
                continue;
            }
            let snippet = found.map(|m| snippet(&m.text, &q)).unwrap_or_default();
            hits.push(SearchHit { chat_id: chat.id, title: chat.title, snippet, updated: chat.updated });
        }
        hits.sort_by(|a, b| b.updated.cmp(&a.updated));
        hits.truncate(50);
        hits
    }

    // ---- context files -------------------------------------------------------------------------------------------

    pub fn add_file(&self, chat_id: &str, name: &str, mime: &str, bytes: &[u8]) -> Result<Chat> {
        let name = files::clean_name(name);
        let (mime, content) = files::classify(&name, mime, bytes)?;
        let mut chat = self.load_chat(chat_id)?;
        let total: u64 = chat.files.iter().map(|f| f.size).sum::<u64>() + bytes.len() as u64;
        if total > files::MAX_CHAT_FILE_BYTES {
            return Err(Error::Invalid(format!(
                "A chat can hold up to {} MB of files. Remove one first.",
                files::MAX_CHAT_FILE_BYTES / 1024 / 1024
            )));
        }
        let (text, data_b64) = match content {
            Content::Text(t) => (Some(t), None),
            Content::Binary => (None, Some(base64::engine::general_purpose::STANDARD.encode(bytes))),
        };
        chat.files.push(ContextFile { id: uuid::Uuid::new_v4().to_string(), name, mime, size: bytes.len() as u64, text, data_b64 });
        chat.updated = now_ms();
        self.save_chat(&chat)?;
        Ok(chat)
    }

    pub fn remove_file(&self, chat_id: &str, file_id: &str) -> Result<Chat> {
        let mut chat = self.load_chat(chat_id)?;
        chat.files.retain(|f| f.id != file_id);
        self.save_chat(&chat)?;
        Ok(chat)
    }

    // ---- memory --------------------------------------------------------------------------------------------------
    //
    // Every bot has its own memory. The methods without `_for` are Kodex's, which is what the app had before bots.

    pub(crate) fn memory_path(&self, bot_id: &str) -> Result<PathBuf> {
        if !valid_id(bot_id) {
            return Err(Error::NotFound);
        }
        Ok(self.root.join("memory").join(format!("{bot_id}.json")))
    }

    pub fn list_memory(&self) -> Vec<MemoryItem> {
        self.list_memory_for(KODEX_ID)
    }

    pub fn list_memory_for(&self, bot_id: &str) -> Vec<MemoryItem> {
        self.memory_path(bot_id).ok().and_then(|p| fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn save_memory(&self, bot_id: &str, items: &[MemoryItem]) -> Result<()> {
        fs::create_dir_all(self.root.join("memory"))?;
        Self::write_atomic(&self.memory_path(bot_id)?, &serde_json::to_vec_pretty(items)?, false)
    }

    pub fn add_memory(&self, text: &str) -> Result<Vec<MemoryItem>> {
        self.add_memory_for(KODEX_ID, text)
    }

    pub fn add_memory_for(&self, bot_id: &str, text: &str) -> Result<Vec<MemoryItem>> {
        let text = text.trim();
        if text.is_empty() {
            return Err(Error::Invalid("Write something to remember.".into()));
        }
        if !self.list_bots().iter().any(|b| b.id == bot_id) {
            return Err(Error::Invalid("That bot doesn't exist any more.".into()));
        }
        let mut items = self.list_memory_for(bot_id);
        if items.iter().any(|m| m.text == text) {
            return Ok(items);
        }
        if items.len() >= 200 {
            return Err(Error::Invalid("Memory is full. Delete something first.".into()));
        }
        items.push(MemoryItem { id: uuid::Uuid::new_v4().to_string(), text: text.chars().take(500).collect(), created: now_ms() });
        self.save_memory(bot_id, &items)?;
        Ok(items)
    }

    pub fn delete_memory(&self, id: &str) -> Result<Vec<MemoryItem>> {
        self.delete_memory_for(KODEX_ID, id)
    }

    pub fn delete_memory_for(&self, bot_id: &str, id: &str) -> Result<Vec<MemoryItem>> {
        let mut items = self.list_memory_for(bot_id);
        items.retain(|m| m.id != id);
        self.save_memory(bot_id, &items)?;
        Ok(items)
    }
}

fn snippet(text: &str, q_lower: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let lower: Vec<char> = text.to_lowercase().chars().collect();
    let needle: Vec<char> = q_lower.chars().collect();
    // Lowercasing can change length for rare characters; fall back to the start of the text then.
    let pos = if lower.len() == chars.len() {
        (0..lower.len().saturating_sub(needle.len() - 1)).find(|&i| lower[i..i + needle.len()] == needle[..])
    } else {
        None
    };
    let start = pos.unwrap_or(0).saturating_sub(30);
    let end = (start + 110).min(chars.len());
    let mut s: String = chars[start..end].iter().collect::<String>().replace('\n', " ");
    if start > 0 {
        s.insert(0, '…');
    }
    if end < chars.len() {
        s.push('…');
    }
    s
}
