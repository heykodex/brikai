//! Thin Tauri layer. Every command forwards to `brikai-core`, which holds the logic and the tests.
//! The API key is read here, in Rust, and is never sent to the web view.

use base64::Engine as _;
use brikai_core::{
    engine, ChatSummary, ChatView, Effort, Gemini, MemoryItem, ModelInfo, SearchHit, Settings, Store,
};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

struct AppState {
    store: Store,
    gemini: Gemini,
    running: Mutex<HashMap<String, Arc<AtomicBool>>>,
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

#[tauri::command]
fn key_status(state: State<'_, AppState>) -> bool {
    state.store.has_key()
}

/// Checks the key with Google first, and saves it on this computer only if Google accepts it.
#[tauri::command]
async fn save_key(state: State<'_, AppState>, key: String) -> Result<Vec<ModelInfo>, String> {
    let key = key.trim().to_string();
    let models = state.gemini.list_models(&key).await.map_err(msg)?;
    state.store.save_key(&key).map_err(msg)?;
    Ok(models)
}

#[tauri::command]
fn reset_key(state: State<'_, AppState>) -> Result<(), String> {
    for flag in state.running.lock().map_err(msg)?.values() {
        flag.store(true, Ordering::Relaxed);
    }
    state.store.reset_key().map_err(msg)
}

#[tauri::command]
async fn list_models(state: State<'_, AppState>) -> Result<Vec<ModelInfo>, String> {
    let key = state.store.load_key().map_err(msg)?.ok_or_else(|| msg(brikai_core::Error::NoKey))?;
    state.gemini.list_models(&key).await.map_err(msg)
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
fn create_chat(state: State<'_, AppState>, model: String, effort: Effort) -> Result<ChatView, String> {
    state.store.create_chat(&model, effort).map(|c| c.view()).map_err(msg)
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
fn set_chat_options(state: State<'_, AppState>, chat_id: String, model: String, effort: Effort) -> Result<ChatView, String> {
    state.store.set_chat_options(&chat_id, &model, effort).map(|c| c.view()).map_err(msg)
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

#[tauri::command]
fn list_memory(state: State<'_, AppState>) -> Vec<MemoryItem> {
    state.store.list_memory()
}

#[tauri::command]
fn add_memory(state: State<'_, AppState>, text: String) -> Result<Vec<MemoryItem>, String> {
    state.store.add_memory(&text).map_err(msg)
}

#[tauri::command]
fn delete_memory(state: State<'_, AppState>, id: String) -> Result<Vec<MemoryItem>, String> {
    state.store.delete_memory(&id).map_err(msg)
}

/// Streams the reply to the window as `chat-delta` events and returns the saved chat when it finishes.
#[tauri::command]
async fn send_message(app: AppHandle, state: State<'_, AppState>, chat_id: String, text: String) -> Result<ChatView, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    state.running.lock().map_err(msg)?.insert(chat_id.clone(), cancel.clone());

    let emitter = app.clone();
    let id = chat_id.clone();
    let mut on_delta = move |d: &str| {
        let _ = emitter.emit("chat-delta", DeltaEvent { chat_id: id.clone(), delta: d.to_string() });
    };
    let result = engine::send_message(&state.store, &state.gemini, &chat_id, &text, &cancel, &mut on_delta).await;

    if let Ok(mut running) = state.running.lock() {
        running.remove(&chat_id);
    }
    result.map_err(msg)
}

#[tauri::command]
fn stop_generation(state: State<'_, AppState>, chat_id: String) {
    if let Ok(running) = state.running.lock() {
        if let Some(flag) = running.get(&chat_id) {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let store = Store::open(dir)?;
            app.manage(AppState { store, gemini: Gemini::new(), running: Mutex::new(HashMap::new()) });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            key_status,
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running Brik AI");
}
