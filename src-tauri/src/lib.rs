//! Thin Tauri layer. Every command forwards to `brikai-core`, which holds the logic and the tests.
//! The API key is read here, in Rust, and is never sent to the web view.

use base64::Engine as _;
use brikai_bridge::{AgentState, Approval as BridgeApproval, Bridge, BridgeError, Decision, Snapshot};
use brikai_core::{
    engine, studio, ChatSummary, ChatView, Effort, Llm, MemoryItem, ModelInfo, ProviderId, SearchHit, Settings, Store,
};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

struct AppState {
    store: Store,
    bridge: Bridge,
    llm: Llm,
    running: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

/// Lets the Studio agent run its tools through the local bridge to the plugin.
struct BridgeTools(Bridge);

impl studio::Tools for BridgeTools {
    fn call<'a>(
        &'a self,
        name: &'a str,
        args: serde_json::Value,
        approval: Option<studio::Approval>,
    ) -> futures_util::future::BoxFuture<'a, Result<serde_json::Value, studio::ToolFailure>> {
        Box::pin(async move {
            let approval = approval.map(|a| BridgeApproval { kind: a.kind, file: a.file, summary: a.summary, detail: a.detail });
            self.0.run_tool(name, args, approval).await.map_err(|e| studio::ToolFailure {
                declined: matches!(e, BridgeError::Denied | BridgeError::PermissionTimedOut),
                message: e.to_string(),
            })
        })
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StepEvent {
    chat_id: String,
    index: usize,
    step: brikai_core::Step,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DeltaEvent {
    chat_id: String,
    delta: String,
}

fn msg<E: ToString>(e: E) -> String {
    e.to_string()
}

/// True when at least one provider has a key saved.
#[tauri::command]
fn key_status(state: State<'_, AppState>) -> bool {
    !state.store.providers_with_keys().is_empty()
}

/// A provider as the window shows it: who it is, whether its key is saved, and where.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderStatus {
    #[serde(flatten)]
    info: brikai_core::ProviderInfo,
    has_key: bool,
    storage: brikai_core::KeyStorage,
}

#[tauri::command]
fn providers(state: State<'_, AppState>) -> Vec<ProviderStatus> {
    brikai_core::all_provider_info()
        .into_iter()
        .map(|info| {
            let storage = state.store.key_storage_for(info.id);
            ProviderStatus { has_key: storage.kind != "none", info, storage }
        })
        .collect()
}

/// Checks the key with the provider first, and saves it on this computer only if the provider accepts it.
#[tauri::command]
async fn save_key(state: State<'_, AppState>, provider: ProviderId, key: String) -> Result<Vec<ModelInfo>, String> {
    let key = key.trim().to_string();
    let models = state.llm.list_models(provider, &key).await.map_err(msg)?;
    state.store.save_key_for(provider, &key).map_err(msg)?;
    Ok(models)
}

/// Removes one provider's key. Chats that are answering with it are stopped.
#[tauri::command]
fn reset_key(state: State<'_, AppState>, provider: ProviderId) -> Result<(), String> {
    let running = state.running.lock().map_err(msg)?;
    for chat in state.store.list_chats() {
        if let (Some(flag), Ok(c)) = (running.get(&chat.id), state.store.load_chat(&chat.id)) {
            if c.provider == provider {
                flag.store(true, Ordering::Relaxed);
            }
        }
    }
    drop(running);
    state.store.reset_key_for(provider).map_err(msg)
}

#[tauri::command]
async fn list_models(state: State<'_, AppState>, provider: ProviderId) -> Result<Vec<ModelInfo>, String> {
    let key = state.store.load_key_for(provider).map_err(msg)?.ok_or_else(|| msg(brikai_core::Error::NoKey))?;
    state.llm.list_models(provider, &key).await.map_err(msg)
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.store.load_settings()
}

#[tauri::command]
fn data_dir(state: State<'_, AppState>) -> String {
    state.store.root().display().to_string()
}

#[tauri::command]
fn list_chats(state: State<'_, AppState>) -> Vec<ChatSummary> {
    state.store.list_chats()
}

#[tauri::command]
fn create_chat(state: State<'_, AppState>, provider: ProviderId, model: String, effort: Effort, studio: Option<bool>, bot_id: Option<String>) -> Result<ChatView, String> {
    state.bridge.set_agent_model(Some(model.clone()));
    let bot = bot_id.unwrap_or_else(|| brikai_core::KODEX_ID.to_string());
    let chat = state.store.create_chat_with(&bot, provider, &model, effort, studio.unwrap_or(false)).map_err(msg)?;
    // Remember the choice, so the next new chat starts with the same provider and model.
    state.store.set_chat_provider_options(&chat.id, provider, &model, effort).map(|c| c.view()).map_err(msg)
}

#[tauri::command]
fn get_chat(state: State<'_, AppState>, chat_id: String) -> Result<ChatView, String> {
    state.store.load_chat(&chat_id).map(|c| c.view()).map_err(msg)
}

#[tauri::command]
fn delete_chat(state: State<'_, AppState>, chat_id: String) -> Result<(), String> {
    state.store.delete_chat(&chat_id).map_err(msg)
}

#[tauri::command]
fn rename_chat(state: State<'_, AppState>, chat_id: String, title: String) -> Result<ChatView, String> {
    state.store.rename_chat(&chat_id, &title).map(|c| c.view()).map_err(msg)
}

#[tauri::command]
fn set_chat_options(state: State<'_, AppState>, chat_id: String, provider: ProviderId, model: String, effort: Effort) -> Result<ChatView, String> {
    state.bridge.set_agent_model(Some(model.clone()));
    state.store.set_chat_provider_options(&chat_id, provider, &model, effort).map(|c| c.view()).map_err(msg)
}

#[tauri::command]
fn add_file(state: State<'_, AppState>, chat_id: String, name: String, mime: String, data_b64: String) -> Result<ChatView, String> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(data_b64.as_bytes()).map_err(msg)?;
    state.store.add_file(&chat_id, &name, &mime, &bytes).map(|c| c.view()).map_err(msg)
}

#[tauri::command]
fn remove_file(state: State<'_, AppState>, chat_id: String, file_id: String) -> Result<ChatView, String> {
    state.store.remove_file(&chat_id, &file_id).map(|c| c.view()).map_err(msg)
}

#[tauri::command]
fn search_chats(state: State<'_, AppState>, query: String) -> Vec<SearchHit> {
    state.store.search(&query)
}

fn bot_or_kodex(bot_id: Option<String>) -> String {
    bot_id.unwrap_or_else(|| brikai_core::KODEX_ID.to_string())
}

#[tauri::command]
fn list_memory(state: State<'_, AppState>, bot_id: Option<String>) -> Vec<MemoryItem> {
    state.store.list_memory_for(&bot_or_kodex(bot_id))
}

#[tauri::command]
fn add_memory(state: State<'_, AppState>, text: String, bot_id: Option<String>) -> Result<Vec<MemoryItem>, String> {
    state.store.add_memory_for(&bot_or_kodex(bot_id), &text).map_err(msg)
}

#[tauri::command]
fn delete_memory(state: State<'_, AppState>, id: String, bot_id: Option<String>) -> Result<Vec<MemoryItem>, String> {
    state.store.delete_memory_for(&bot_or_kodex(bot_id), &id).map_err(msg)
}

#[tauri::command]
fn list_bots(state: State<'_, AppState>) -> Vec<brikai_core::Bot> {
    state.store.list_bots()
}

#[tauri::command]
fn create_bot(state: State<'_, AppState>, name: String, speciality: String, image: Option<String>) -> Result<brikai_core::Bot, String> {
    state.store.create_bot(&name, &speciality, image).map_err(msg)
}

#[tauri::command]
fn update_bot(state: State<'_, AppState>, id: String, name: String, speciality: String, image: Option<String>) -> Result<brikai_core::Bot, String> {
    state.store.update_bot(&id, &name, &speciality, image).map_err(msg)
}

/// Stops anything the bot is doing, then deletes it. Its chats move to Kodex.
#[tauri::command]
fn delete_bot(state: State<'_, AppState>, id: String) -> Result<(), String> {
    for chat in state.store.list_chats().into_iter().filter(|c| c.bot_id == id) {
        if let Some(flag) = state.running.lock().map_err(msg)?.get(&chat.id) {
            flag.store(true, Ordering::Relaxed);
        }
    }
    state.store.delete_bot(&id).map_err(msg)
}

#[tauri::command]
fn usage_report(state: State<'_, AppState>, days: u32, tz_offset_min: i64) -> brikai_core::UsageReport {
    state.store.usage_report(brikai_core::store::now_ms(), days, tz_offset_min)
}

#[tauri::command]
fn clear_usage(state: State<'_, AppState>) -> Result<(), String> {
    state.store.clear_usage().map_err(msg)
}

#[tauri::command]
fn context_report(state: State<'_, AppState>, chat_id: String) -> Result<brikai_core::ContextReport, String> {
    state.store.context_report(&chat_id).map_err(msg)
}

/// The chats that are answering right now, so the window can show which bots are busy.
#[tauri::command]
fn running_chats(state: State<'_, AppState>) -> Vec<String> {
    state.running.lock().map(|r| r.keys().cloned().collect()).unwrap_or_default()
}

/// Streams the reply to the window as `chat-delta` events and returns the saved chat when it finishes.
#[tauri::command]
async fn send_message(app: AppHandle, state: State<'_, AppState>, chat_id: String, text: String) -> Result<ChatView, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        // Different chats can answer at the same time. The same chat can't answer twice.
        let mut running = state.running.lock().map_err(msg)?;
        if running.contains_key(&chat_id) {
            return Err("This chat is still answering. Wait for it or press Stop.".into());
        }
        running.insert(chat_id.clone(), cancel.clone());
    }

    let emitter = app.clone();
    let id = chat_id.clone();
    let mut on_delta = move |d: &str| {
        let _ = emitter.emit("chat-delta", DeltaEvent { chat_id: id.clone(), delta: d.to_string() });
    };
    state.bridge.set_agent_state(AgentState::Working);
    let loaded = state.store.load_chat(&chat_id).ok();
    let is_studio = loaded.as_ref().map(|c| c.studio).unwrap_or(false);
    if is_studio {
        if let Some(c) = &loaded {
            state.bridge.set_agent_name(&state.store.get_bot(&c.bot_id).name);
        }
    }
    let result = if is_studio {
        // Brik Studio chats let the model read and change the connected Studio project, one approved change at a time.
        let step_emitter = app.clone();
        let step_chat = chat_id.clone();
        let mut on_step = move |index: usize, step: &brikai_core::Step| {
            let _ = step_emitter.emit("chat-step", StepEvent { chat_id: step_chat.clone(), index, step: step.clone() });
        };
        let tools = BridgeTools(state.bridge.clone());
        studio::send_studio_message(&state.store, &state.llm, &tools, &chat_id, &text, &cancel, &mut on_delta, &mut on_step).await
    } else {
        engine::send_message(&state.store, &state.llm, &chat_id, &text, &cancel, &mut on_delta).await
    };
    // Only go idle when no other bot is still working.
    let others_running = match state.running.lock() {
        Ok(mut running) => {
            running.remove(&chat_id);
            !running.is_empty()
        }
        Err(_) => false,
    };
    if !others_running {
        state.bridge.set_agent_state(AgentState::Idle);
    }
    result.map_err(msg)
}

#[tauri::command]
fn bridge_snapshot(state: State<'_, AppState>) -> Snapshot {
    state.bridge.snapshot()
}

#[tauri::command]
fn bridge_resolve_pairing(state: State<'_, AppState>, id: String, approve: bool) -> Result<(), String> {
    state.bridge.resolve_pairing(&id, approve).map_err(msg)
}

#[tauri::command]
fn bridge_disconnect(state: State<'_, AppState>) {
    state.bridge.disconnect();
}

#[tauri::command]
fn bridge_resolve_permission(state: State<'_, AppState>, id: String, allow: bool) -> bool {
    state.bridge.resolve_permission(&id, if allow { Decision::Allow } else { Decision::Deny })
}

#[tauri::command]
fn stop_generation(state: State<'_, AppState>, chat_id: String) {
    if let Ok(running) = state.running.lock() {
        if let Some(flag) = running.get(&chat_id) {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

/// Opens the store with the operating system's secure store for each provider's API key.
/// If the secure store can't be set up, the key falls back to a private file and Settings says so.
fn open_store(dir: std::path::PathBuf) -> Result<Store, Box<dyn std::error::Error>> {
    #[cfg(target_os = "windows")]
    let label = "Windows Credential Manager";
    #[cfg(target_os = "macos")]
    let label = "the macOS Keychain";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let label = "your desktop's keyring (Secret Service)";
    let mut store = Store::open(dir)?;
    for provider in brikai_core::ALL_PROVIDERS {
        // Gemini keeps the entry name earlier versions used, so an existing key is found.
        let account = format!("{}-api-key", provider.as_str());
        if let Ok(k) = brikai_core::secrets::Keychain::new("io.github.heykodex.brikai", &account, label) {
            store = store.with_secrets(provider, std::sync::Arc::new(k));
        }
    }
    Ok(store)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let store = open_store(dir)?;
            let bridge = Bridge::new(env!("CARGO_PKG_VERSION"));
            bridge.set_agent_model(store.load_settings().model);

            // Listen for the Roblox Studio plugin on this computer only, and tell the window whenever the connection changes.
            let handle = app.handle().clone();
            let b = bridge.clone();
            tauri::async_runtime::spawn(async move {
                let _ = b.start().await;
                let mut rx = b.subscribe();
                loop {
                    let _ = handle.emit("bridge-changed", b.snapshot());
                    if rx.changed().await.is_err() {
                        break;
                    }
                }
            });

            app.manage(AppState { store, bridge, llm: Llm::new(), running: Mutex::new(HashMap::new()) });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            key_status, providers, list_bots, create_bot, update_bot, delete_bot, usage_report, clear_usage, context_report, running_chats,
            save_key,
            reset_key,
            list_models,
            get_settings,
            data_dir,
            list_chats,
            create_chat,
            get_chat,
            delete_chat,
            rename_chat,
            set_chat_options,
            add_file,
            remove_file,
            search_chats,
            list_memory,
            add_memory,
            delete_memory,
            send_message,
            stop_generation,
            bridge_snapshot,
            bridge_resolve_pairing,
            bridge_disconnect,
            bridge_resolve_permission,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Brik AI");
}
