//! Brik Studio: lets the model read and change the connected Roblox Studio project.
//!
//! The model gets a few tools. Reading is free. Anything that changes the project is shown to the person first,
//! with a diff, and runs only if they allow it. The tools themselves run elsewhere (in the Studio plugin, reached
//! through the app's local bridge), so this module only talks to them through the `Tools` trait.

use crate::diff::{all_added, line_diff};
use crate::error::{Error, Result};
use crate::gemini::{build_request_with, studio_system_prompt, Gemini, ToolCall};
use crate::store::{now_ms, Store};
use crate::types::*;
use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

const MAX_TURNS: usize = 16;

/// What the person is shown before a change is made.
#[derive(Debug, Clone, PartialEq)]
pub struct Approval {
    pub kind: String,
    pub file: String,
    pub summary: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolFailure {
    pub message: String,
    /// True when the person declined, so the model is told not to try again.
    pub declined: bool,
}

/// Runs a tool in Studio. Implemented by the desktop app on top of the bridge.
pub trait Tools: Send + Sync {
    fn call<'a>(&'a self, name: &'a str, args: Value, approval: Option<Approval>) -> BoxFuture<'a, std::result::Result<Value, ToolFailure>>;
}

pub fn declarations() -> Value {
    let s = |d: &str| json!({ "type": "STRING", "description": d });
    json!([{ "functionDeclarations": [
        { "name": "list_tree",
          "description": "Lists the children of an instance in the open place so you can see how the project is organised. Start with an empty path to see the services.",
          "parameters": { "type": "OBJECT", "properties": {
              "path": s("Slash-separated path from the DataModel, such as ServerScriptService/Combat. Empty for the top level."),
              "depth": { "type": "INTEGER", "description": "How many levels to list. 1 to 4. Default 2." } } } },
        { "name": "read_script",
          "description": "Reads one script (Script, LocalScript or ModuleScript). Returns its source and a hash. Always read a script before you change it.",
          "parameters": { "type": "OBJECT", "properties": { "path": s("Slash-separated path to the script.") }, "required": ["path"] } },
        { "name": "search_scripts",
          "description": "Searches every script for a piece of text (case-insensitive). Returns script paths with the matching lines.",
          "parameters": { "type": "OBJECT", "properties": { "query": s("Text to look for.") }, "required": ["query"] } },
        { "name": "get_selection",
          "description": "Returns what the user currently has selected in Studio.",
          "parameters": { "type": "OBJECT", "properties": {} } },
        { "name": "update_script",
          "description": "Replaces the whole source of an existing script. The user sees a diff and must allow it. Send the complete new source, not a fragment.",
          "parameters": { "type": "OBJECT", "properties": {
              "path": s("Slash-separated path to the script."),
              "source": s("The complete new source."),
              "base_hash": s("The hash returned by read_script for the version you edited. The change is refused if the script has changed since."),
              "reason": s("One short sentence on what this change does.") },
            "required": ["path", "source", "base_hash"] } },
        { "name": "create_script",
          "description": "Creates a new script. The user must allow it.",
          "parameters": { "type": "OBJECT", "properties": {
              "parent": s("Slash-separated path of the parent, such as ServerScriptService."),
              "name": s("Name of the new script."),
              "class_name": { "type": "STRING", "enum": ["Script", "LocalScript", "ModuleScript"], "description": "Script type." },
              "source": s("The complete source."),
              "reason": s("One short sentence on why this script is needed.") },
            "required": ["parent", "name", "class_name", "source"] } }
    ] }])
}

pub fn studio_prompt(memory: &[MemoryItem]) -> String {
    studio_prompt_for(None, memory)
}

pub fn studio_prompt_for(bot: Option<&Bot>, memory: &[MemoryItem]) -> String {
    let base = match bot {
        Some(b) => crate::gemini::bot_prompt(b, memory, true),
        None => studio_system_prompt(memory),
    };
    format!(
        "{base}\n\nYou are working inside the user's open Roblox Studio project through tools. Read before you write: \
         use list_tree, search_scripts and read_script to understand the project, then make the smallest change that \
         solves the problem. Never guess a script's contents. To change a script, call read_script first and pass its \
         hash as base_hash. Send the complete new source in update_script. Every change is shown to the user as a diff \
         and they decide whether to allow it. If they decline, do not try the same change again; ask what they want \
         instead. If a tool fails, read the message and adapt. When you finish, say briefly what you changed and why. \
         Studio's Undo (Ctrl+Z) reverts each change in one step, and you can remind the user of that. Do not claim you \
         changed something unless the tool reported success."
    )
}

fn target_of(name: &str, args: &Value) -> String {
    let get = |k: &str| args[k].as_str().unwrap_or("").to_string();
    match name {
        "create_script" => format!("{}/{}", get("parent").trim_end_matches('/'), get("name")),
        "search_scripts" => format!("\"{}\"", get("query")),
        "get_selection" => "selection".into(),
        "list_tree" => {
            let p = get("path");
            if p.is_empty() { "project".into() } else { p }
        }
        _ => get("path"),
    }
}

fn lines(s: &str) -> usize {
    s.lines().count()
}

/// Works out what the person will be asked to approve, or returns a failure to hand straight back to the model.
async fn prepare(tools: &dyn Tools, name: &str, args: &Value) -> std::result::Result<Option<Approval>, ToolFailure> {
    let bad = |m: &str| ToolFailure { message: m.to_string(), declined: false };
    match name {
        "update_script" => {
            let path = args["path"].as_str().filter(|p| !p.is_empty()).ok_or_else(|| bad("update_script needs a path."))?;
            let source = args["source"].as_str().ok_or_else(|| bad("update_script needs the complete new source."))?;
            if args["base_hash"].as_str().is_none_or(str::is_empty) {
                return Err(bad("update_script needs base_hash from read_script. Read the script first."));
            }
            let current = tools.call("read_script", json!({ "path": path }), None).await?;
            let old = current["source"].as_str().unwrap_or_default();
            if current["hash"] != args["base_hash"] {
                return Err(bad("The script has changed since you read it. Read it again and redo the change."));
            }
            let d = line_diff(old, source);
            if d.added == 0 && d.removed == 0 {
                return Err(bad("That is identical to the current source, so nothing would change."));
            }
            let why = args["reason"].as_str().unwrap_or("").trim();
            let counts = format!("+{} -{} lines", d.added, d.removed);
            Ok(Some(Approval {
                kind: "edit".into(),
                file: path.to_string(),
                summary: if why.is_empty() { counts } else { format!("{why} ({counts})") },
                detail: Some(d.text),
            }))
        }
        "create_script" => {
            let (parent, nm, class) = (args["parent"].as_str().unwrap_or(""), args["name"].as_str().unwrap_or(""), args["class_name"].as_str().unwrap_or(""));
            let source = args["source"].as_str().ok_or_else(|| bad("create_script needs source."))?;
            if nm.is_empty() || parent.is_empty() {
                return Err(bad("create_script needs a parent and a name."));
            }
            let why = args["reason"].as_str().unwrap_or("").trim();
            let what = format!("{class} with {} lines", lines(source));
            Ok(Some(Approval {
                kind: "create".into(),
                file: format!("{}/{nm}", parent.trim_end_matches('/')),
                summary: if why.is_empty() { what } else { format!("{why} ({what})") },
                detail: Some(all_added(source).text),
            }))
        }
        _ => Ok(None),
    }
}

fn short(v: &Value) -> Value {
    // Keep tool results to a size the model can use. Scripts are capped by the plugin already.
    v.clone()
}

/// Sends one message in a Brik Studio chat. The model may call tools several times before it answers.
/// `on_step` is told about each tool call when it starts and again when it ends, with the same `index`.
pub async fn send_studio_message(
    store: &Store,
    gemini: &Gemini,
    tools: &dyn Tools,
    chat_id: &str,
    text: &str,
    cancel: &AtomicBool,
    on_delta: &mut (dyn FnMut(&str) + Send),
    on_step: &mut (dyn FnMut(usize, &Step) + Send),
) -> Result<ChatView> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Error::Invalid("Write a message first.".into()));
    }
    let key = store.load_key()?.ok_or(Error::NoKey)?;
    let mut chat = store.load_chat(chat_id)?;
    chat.messages.push(Message { id: uuid::Uuid::new_v4().to_string(), role: Role::User, text: text.to_string(), ts: now_ms(), error: false, steps: vec![] });
    if chat.title == DEFAULT_TITLE {
        chat.title = crate::engine::title_from(text);
    }
    chat.updated = now_ms();
    store.save_chat(&chat)?;

    let bot = store.get_bot(&chat.bot_id);
    let memory = store.list_memory_for(&bot.id);
    let mut body = build_request_with(&chat, &memory, &studio_prompt_for(Some(&bot), &memory));
    body["tools"] = declarations();
    let mut contents: Vec<Value> = body["contents"].as_array().cloned().unwrap_or_default();

    let mut steps: Vec<Step> = vec![];
    let mut reply = String::new();
    let mut failure: Option<String> = None;
    // Every turn sends the whole context again, so the run's cost is the sum. The last turn shows how big the context is.
    let mut spent = Usage::default();
    let mut last_turn: Option<Usage> = None;

    'turns: for turn_no in 0..MAX_TURNS {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        body["contents"] = Value::Array(contents.clone());
        let turn = match gemini.stream_turn(&key, &chat.model, &body, cancel, on_delta).await {
            Ok(t) => t,
            Err(e) => {
                failure = Some(e.to_string());
                break;
            }
        };
        if !turn.usage.is_empty() {
            spent.add(&turn.usage);
            last_turn = Some(turn.usage);
        }
        if !turn.text.is_empty() {
            if !reply.is_empty() {
                reply.push_str("\n\n");
            }
            reply.push_str(&turn.text);
        }
        if turn.calls.is_empty() {
            break;
        }
        if turn_no + 1 == MAX_TURNS {
            failure = Some("Brik stopped after too many steps in a row. Ask again to continue.".into());
            break;
        }
        contents.push(json!({ "role": "model", "parts": turn.parts }));

        let mut responses: Vec<Value> = vec![];
        for ToolCall { name, args } in turn.calls {
            let index = steps.len();
            steps.push(Step { tool: name.clone(), target: target_of(&name, &args), status: StepStatus::Running, detail: None });
            on_step(index, &steps[index]);

            let outcome = if cancel.load(Ordering::Relaxed) {
                Err(ToolFailure { message: "Stopped by the user.".into(), declined: true })
            } else {
                match prepare(tools, &name, &args).await {
                    Ok(approval) => tools.call(&name, args.clone(), approval.clone()).await.map(|v| (v, approval)),
                    Err(f) => Err(f),
                }
            };
            let response = match outcome {
                Ok((value, approval)) => {
                    steps[index].status = StepStatus::Done;
                    steps[index].detail = approval.map(|a| a.summary);
                    json!({ "result": short(&value) })
                }
                Err(f) => {
                    steps[index].status = if f.declined { StepStatus::Denied } else { StepStatus::Failed };
                    steps[index].detail = Some(f.message.clone());
                    json!({ "error": if f.declined { format!("{} Do not retry this change.", f.message) } else { f.message } })
                }
            };
            on_step(index, &steps[index]);
            responses.push(json!({ "functionResponse": { "name": name, "response": response } }));
        }
        contents.push(json!({ "role": "user", "parts": responses }));
        if cancel.load(Ordering::Relaxed) {
            break 'turns;
        }
    }

    if !spent.is_empty() {
        chat.last_usage = last_turn;
        let _ = store.record_usage(&crate::usage::UsageRecord { ts: now_ms(), bot_id: bot.id.clone(), chat_id: chat.id.clone(), model: chat.model.clone(), studio: true, usage: spent });
    }
    if let Some(msg) = failure {
        chat.messages.push(Message { id: uuid::Uuid::new_v4().to_string(), role: Role::Model, text: msg, ts: now_ms(), error: true, steps });
    } else if !reply.is_empty() || !steps.is_empty() {
        chat.messages.push(Message { id: uuid::Uuid::new_v4().to_string(), role: Role::Model, text: reply, ts: now_ms(), error: false, steps });
    }
    chat.updated = now_ms();
    store.save_chat(&chat)?;
    Ok(chat.view())
}
