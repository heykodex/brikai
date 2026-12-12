//! The local link between the desktop app and the Roblox Studio plugin.
//!
//! The app listens on `127.0.0.1` only. The plugin asks to pair, the person approves in the app (and compares a
//! four digit code shown on both sides), and the plugin then receives a session token. After that the plugin
//! follows a status feed and can answer permission requests. The plugin never sends prompts: only the app does.

mod server;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::watch;

pub use server::router;

pub const PROTOCOL: u32 = 1;
pub const FIRST_PORT: u16 = 38917;
pub const LAST_PORT: u16 = 38926;
pub const PAIRING_TTL_MS: u64 = 120_000;
pub const ONLINE_MS: u64 = 45_000;
const MIN_PAIRING_GAP_MS: u64 = 1_500;

pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

fn system_clock() -> Clock {
    Arc::new(|| SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0))
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum BridgeError {
    #[error("No Roblox Studio window is connected.")]
    NoSession,
    #[error("Another permission request is already waiting.")]
    Busy,
    #[error("That request is no longer pending.")]
    NotPending,
    #[error("Could not listen on a local port ({FIRST_PORT} to {LAST_PORT} are all in use).")]
    NoPort,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioInfo {
    #[serde(default)]
    pub place_name: String,
    #[serde(default)]
    pub place_id: u64,
    #[serde(default)]
    pub studio_version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentState {
    Idle,
    Working,
    Waiting,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Agent {
    pub name: String,
    pub model: Option<String>,
    pub state: AgentState,
    pub current_file: Option<String>,
    pub files_edited: u32,
    /// Most recent first, at most five.
    pub recent_files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRequest {
    pub id: String,
    pub kind: String,
    pub file: Option<String>,
    pub summary: String,
    pub requested_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Allow,
    Deny,
    TimedOut,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub id: String,
    pub connected_ms: u64,
    pub last_seen_ms: u64,
    pub online: bool,
    pub studio: StudioInfo,
    pub plugin_version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingInfo {
    pub id: String,
    pub code: String,
    pub studio: StudioInfo,
    pub plugin_version: String,
    pub created_ms: u64,
    pub expires_ms: u64,
}

/// Everything the app's interface needs to draw the connection.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub rev: u64,
    pub now_ms: u64,
    pub port: Option<u16>,
    pub app_kind: &'static str,
    pub app_version: String,
    pub pairing: Option<PairingInfo>,
    pub session: Option<SessionInfo>,
    pub agent: Agent,
    pub permission: Option<PermissionRequest>,
}

#[derive(Clone, PartialEq)]
enum PairStatus {
    Pending,
    Approved(String),
    Denied,
}

struct Pairing {
    info: PairingInfo,
    status: PairStatus,
}

struct Session {
    token: String,
    info: SessionInfo,
}

struct State {
    rev: u64,
    port: Option<u16>,
    pairing: Option<Pairing>,
    session: Option<Session>,
    agent: Agent,
    edited: Vec<String>,
    permission: Option<PermissionRequest>,
    results: HashMap<String, Decision>,
    last_pair_ms: u64,
}

struct Inner {
    state: Mutex<State>,
    tx: watch::Sender<u64>,
    app_version: String,
    clock: Clock,
}

/// Cheap to clone. All clones share one connection state.
#[derive(Clone)]
pub struct Bridge {
    inner: Arc<Inner>,
}

fn short_id(prefix: &str) -> String {
    format!("{prefix}{}", &uuid::Uuid::new_v4().simple().to_string()[..8])
}

fn trunc(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(120).collect()
}

impl Bridge {
    pub fn new(app_version: &str) -> Self {
        Self::with_clock(app_version, system_clock())
    }

    /// `clock` returns milliseconds since the Unix epoch. Tests pass a fake one to control expiry.
    pub fn with_clock(app_version: &str, clock: Clock) -> Self {
        let (tx, _) = watch::channel(0);
        let state = State {
            rev: 0,
            port: None,
            pairing: None,
            session: None,
            agent: Agent { name: "Brik agent".into(), model: None, state: AgentState::Idle, current_file: None, files_edited: 0, recent_files: vec![] },
            edited: vec![],
            permission: None,
            results: HashMap::new(),
            last_pair_ms: 0,
        };
        Bridge { inner: Arc::new(Inner { state: Mutex::new(state), tx, app_version: app_version.to_string(), clock }) }
    }

    fn now(&self) -> u64 {
        (self.inner.clock)()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.inner.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn bump(&self, s: &mut State) {
        s.rev += 1;
        self.inner.tx.send_replace(s.rev);
    }

    /// Drops a pairing request nobody answered in time.
    fn sweep(&self, s: &mut State) {
        let now = self.now();
        if s.pairing.as_ref().is_some_and(|p| p.status == PairStatus::Pending && now >= p.info.expires_ms) {
            s.pairing = None;
            self.bump(s);
        }
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.inner.tx.subscribe()
    }

    pub fn app_version(&self) -> &str {
        &self.inner.app_version
    }

    pub fn port(&self) -> Option<u16> {
        self.lock().port
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut s = self.lock();
        self.sweep(&mut s);
        let now = self.now();
        Snapshot {
            rev: s.rev,
            now_ms: now,
            port: s.port,
            app_kind: "desktop",
            app_version: self.inner.app_version.clone(),
            pairing: s.pairing.as_ref().filter(|p| p.status == PairStatus::Pending).map(|p| p.info.clone()),
            session: s.session.as_ref().map(|x| SessionInfo { online: now.saturating_sub(x.info.last_seen_ms) <= ONLINE_MS, ..x.info.clone() }),
            agent: s.agent.clone(),
            permission: s.permission.clone(),
        }
    }

    // ---- pairing -------------------------------------------------------------------------------------------------

    /// Called by the server when the plugin asks to connect. Returns the pairing id and the code to compare.
    pub(crate) fn begin_pairing(&self, studio: StudioInfo, plugin_version: &str) -> Result<(String, String), u64> {
        let mut s = self.lock();
        self.sweep(&mut s);
        let now = self.now();
        if now.saturating_sub(s.last_pair_ms) < MIN_PAIRING_GAP_MS && s.last_pair_ms != 0 {
            return Err(MIN_PAIRING_GAP_MS);
        }
        s.last_pair_ms = now;
        let n = u32::from_le_bytes(uuid::Uuid::new_v4().as_bytes()[..4].try_into().unwrap()) % 10_000;
        let info = PairingInfo {
            id: uuid::Uuid::new_v4().simple().to_string(),
            code: format!("{n:04}"),
            studio: StudioInfo { place_name: trunc(&studio.place_name), place_id: studio.place_id, studio_version: trunc(&studio.studio_version) },
            plugin_version: trunc(plugin_version),
            created_ms: now,
            expires_ms: now + PAIRING_TTL_MS,
        };
        let out = (info.id.clone(), info.code.clone());
        s.pairing = Some(Pairing { info, status: PairStatus::Pending });
        self.bump(&mut s);
        Ok(out)
    }

    pub(crate) fn pairing_status(&self, id: &str) -> (&'static str, Option<(String, String)>) {
        let mut s = self.lock();
        self.sweep(&mut s);
        match &s.pairing {
            Some(p) if p.info.id == id => match &p.status {
                PairStatus::Pending => ("pending", None),
                PairStatus::Denied => ("denied", None),
                PairStatus::Approved(token) => {
                    let sid = s.session.as_ref().map(|x| x.info.id.clone()).unwrap_or_default();
                    ("approved", Some((token.clone(), sid)))
                }
            },
            _ => ("expired", None),
        }
    }

    /// The person's answer in the app. Approving replaces any earlier session.
    pub fn resolve_pairing(&self, id: &str, approve: bool) -> Result<(), BridgeError> {
        let mut s = self.lock();
        self.sweep(&mut s);
        let now = self.now();
        let (studio, version) = match &s.pairing {
            Some(p) if p.info.id == id && p.status == PairStatus::Pending => (p.info.studio.clone(), p.info.plugin_version.clone()),
            _ => return Err(BridgeError::NotPending),
        };
        if approve {
            let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
            s.session = Some(Session {
                token: token.clone(),
                info: SessionInfo { id: short_id("bk-"), connected_ms: now, last_seen_ms: now, online: true, studio, plugin_version: version },
            });
            if let Some(p) = s.pairing.as_mut() {
                p.status = PairStatus::Approved(token);
            }
        } else if let Some(p) = s.pairing.as_mut() {
            p.status = PairStatus::Denied;
        }
        self.bump(&mut s);
        Ok(())
    }

    // ---- session -------------------------------------------------------------------------------------------------

    /// Checks a token and records that the plugin is still there. Returns false for an unknown token.
    pub(crate) fn touch(&self, token: &str) -> bool {
        let mut s = self.lock();
        let now = self.now();
        let Some(sess) = s.session.as_mut().filter(|x| x.token == token) else { return false };
        let was_offline = now.saturating_sub(sess.info.last_seen_ms) > ONLINE_MS;
        sess.info.last_seen_ms = now;
        if was_offline {
            self.bump(&mut s);
        }
        true
    }

    pub(crate) fn plugin_status(&self) -> serde_json::Value {
        let snap = self.snapshot();
        let s = self.lock();
        let session = s.session.as_ref().map(|x| {
            serde_json::json!({
                "id": x.info.id,
                "connectedMs": x.info.connected_ms,
                "appKind": "desktop",
                "appVersion": self.inner.app_version,
                "connectionType": "local",
                "host": format!("127.0.0.1:{}", s.port.unwrap_or(0)),
            })
        });
        serde_json::json!({
            "rev": snap.rev,
            "serverMs": snap.now_ms,
            "session": session,
            "agent": snap.agent,
            "permission": snap.permission,
        })
    }

    pub(crate) fn rev(&self) -> u64 {
        self.lock().rev
    }

    /// Ends the connection from the app side. The plugin finds out on its next request.
    pub fn disconnect(&self) {
        let mut s = self.lock();
        if s.session.is_none() {
            return;
        }
        s.session = None;
        if let Some(p) = s.permission.take() {
            s.results.insert(p.id, Decision::Deny);
        }
        s.agent.state = AgentState::Idle;
        s.agent.current_file = None;
        self.bump(&mut s);
    }

    pub(crate) fn disconnect_token(&self, token: &str) -> bool {
        if self.lock().session.as_ref().is_some_and(|x| x.token == token) {
            self.disconnect();
            true
        } else {
            false
        }
    }

    // ---- agent ---------------------------------------------------------------------------------------------------

    pub fn set_agent_model(&self, model: Option<String>) {
        let mut s = self.lock();
        if s.agent.model != model {
            s.agent.model = model;
            self.bump(&mut s);
        }
    }

    pub fn set_agent_state(&self, state: AgentState) {
        let mut s = self.lock();
        if s.agent.state != state {
            s.agent.state = state;
            self.bump(&mut s);
        }
    }

    pub fn begin_edit(&self, file: &str) {
        let mut s = self.lock();
        s.agent.current_file = Some(trunc(file));
        s.agent.state = AgentState::Working;
        self.bump(&mut s);
    }

    /// Counts the file as edited (once per file) and clears the current file.
    pub fn end_edit(&self) {
        let mut s = self.lock();
        if let Some(f) = s.agent.current_file.take() {
            if !s.edited.contains(&f) && s.edited.len() < 500 {
                s.edited.push(f.clone());
            }
            s.agent.recent_files.retain(|x| x != &f);
            s.agent.recent_files.insert(0, f);
            s.agent.recent_files.truncate(5);
            s.agent.files_edited = s.edited.len() as u32;
        }
        s.agent.state = AgentState::Idle;
        self.bump(&mut s);
    }

    // ---- permission ----------------------------------------------------------------------------------------------

    /// Asks for permission in both the app and Studio. Either side can answer; the first answer wins.
    pub fn request_permission(&self, kind: &str, file: Option<&str>, summary: &str) -> Result<String, BridgeError> {
        let mut s = self.lock();
        if s.session.is_none() {
            return Err(BridgeError::NoSession);
        }
        if s.permission.is_some() {
            return Err(BridgeError::Busy);
        }
        let req = PermissionRequest { id: short_id("perm-"), kind: trunc(kind), file: file.map(trunc), summary: trunc(summary), requested_ms: self.now() };
        let id = req.id.clone();
        s.permission = Some(req);
        s.agent.state = AgentState::Waiting;
        self.bump(&mut s);
        Ok(id)
    }

    pub fn resolve_permission(&self, id: &str, decision: Decision) -> bool {
        let mut s = self.lock();
        if s.permission.as_ref().map(|p| p.id.as_str()) != Some(id) {
            return false;
        }
        s.permission = None;
        if s.results.len() > 16 {
            s.results.clear();
        }
        s.results.insert(id.to_string(), decision);
        if s.agent.state == AgentState::Waiting {
            s.agent.state = if decision == Decision::Allow { AgentState::Working } else { AgentState::Idle };
        }
        self.bump(&mut s);
        true
    }

    /// Waits for the answer to a permission request. If nobody answers in time the request is withdrawn.
    pub async fn wait_permission(&self, id: &str, timeout: Duration) -> Decision {
        let mut rx = self.subscribe();
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if let Some(d) = self.lock().results.remove(id) {
                return d;
            }
            match tokio::time::timeout_at(deadline, rx.changed()).await {
                Ok(Ok(())) => continue,
                _ => {
                    self.resolve_permission(id, Decision::TimedOut);
                    return self.lock().results.remove(id).unwrap_or(Decision::TimedOut);
                }
            }
        }
    }

    // ---- listening -----------------------------------------------------------------------------------------------

    /// Serves on an already bound listener. Tests bind port 0 and use this.
    pub fn serve(&self, listener: tokio::net::TcpListener) -> u16 {
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
        self.lock().port = Some(port);
        let app = router(self.clone(), port);
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let mut s = self.lock();
        self.bump(&mut s);
        port
    }

    /// Listens on the first free port in the plugin's search range, on this computer only.
    pub async fn start(&self) -> Result<u16, BridgeError> {
        for port in FIRST_PORT..=LAST_PORT {
            if let Ok(l) = tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
                return Ok(self.serve(l));
            }
        }
        Err(BridgeError::NoPort)
    }
}
