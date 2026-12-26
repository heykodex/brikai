use brikai_core::diff::{all_added, line_diff};
use brikai_core::gemini::build_request_with;
use brikai_core::studio::{declarations, Approval, ToolFailure, Tools};
use brikai_core::{studio, Effort, Llm, ProviderId, Message, Role, Step, StepStatus, Store};
use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use tempfile::tempdir;
use wiremock::matchers::{method, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

// ---- diff ------------------------------------------------------------------------------------------------------------

#[test]
fn diff_counts_and_shows_only_what_changed() {
    let old = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj";
    let new = "a\nb\nc\nd\nE\nf\ng\nh\ni\nj\nk";
    let d = line_diff(old, new);
    assert_eq!((d.added, d.removed), (2, 1));
    assert!(d.text.contains("- e") && d.text.contains("+ E") && d.text.contains("+ k"));
    assert!(!d.text.contains("  a"), "lines far from a change are left out");
    assert!(d.text.contains('…'), "a gap between changes is marked");
}

#[test]
fn identical_text_has_no_changes_and_new_text_is_all_added() {
    let same = line_diff("x\ny", "x\ny");
    assert_eq!((same.added, same.removed), (0, 0));
    let new = all_added("one\ntwo\nthree");
    assert_eq!((new.added, new.removed), (3, 0));
    assert_eq!(new.text, "+ one\n+ two\n+ three");
}

#[test]
fn diff_handles_moved_blocks_and_huge_files_without_blowing_up() {
    let d = line_diff("a\nb\nc", "c\na\nb");
    assert_eq!((d.added, d.removed), (1, 1));
    let big_old: String = (0..5000).map(|i| format!("old {i}\n")).collect();
    let big_new: String = (0..5000).map(|i| format!("new {i}\n")).collect();
    let d = line_diff(&big_old, &big_new);
    assert_eq!((d.added, d.removed), (5000, 5000));
}

// ---- agent -----------------------------------------------------------------------------------------------------------

#[test]
fn the_model_is_offered_read_tools_and_two_change_tools() {
    let names: Vec<String> = declarations()[0]["functionDeclarations"].as_array().unwrap().iter().map(|d| d["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(names, ["list_tree", "read_script", "search_scripts", "get_selection", "update_script", "create_script"]);
}

struct Fake {
    calls: Mutex<Vec<(String, Value, Option<Approval>)>>,
    hash: &'static str,
    decline: bool,
}

impl Fake {
    fn new(hash: &'static str, decline: bool) -> Self {
        Fake { calls: Mutex::new(vec![]), hash, decline }
    }
    fn names(&self) -> Vec<String> {
        self.calls.lock().unwrap().iter().map(|c| c.0.clone()).collect()
    }
}

impl Tools for Fake {
    fn call<'a>(&'a self, name: &'a str, args: Value, approval: Option<Approval>) -> BoxFuture<'a, Result<Value, ToolFailure>> {
        Box::pin(async move {
            self.calls.lock().unwrap().push((name.to_string(), args.clone(), approval.clone()));
            match name {
                "read_script" => Ok(json!({ "path": args["path"], "className": "Script", "source": "local coins = 0\ncoins += 1\nprint(coins)", "hash": self.hash })),
                "update_script" | "create_script" if self.decline => Err(ToolFailure { message: "You declined this change in Roblox Studio.".into(), declined: true }),
                "update_script" => Ok(json!({ "hash": "after" })),
                _ => Ok(json!({ "ok": true })),
            }
        })
    }
}

fn call_event(name: &str, args: Value, signature: &str) -> Value {
    json!({ "candidates": [{ "content": { "role": "model", "parts": [{ "functionCall": { "name": name, "args": args }, "thoughtSignature": signature }] } }] })
}

fn text_event(t: &str) -> Value {
    json!({ "candidates": [{ "content": { "role": "model", "parts": [{ "text": t }] } }] })
}

fn sse(events: &[Value]) -> String {
    events.iter().map(|e| format!("data: {e}\r\n\r\n")).collect()
}

async fn script(server: &MockServer, events: &[Value]) {
    Mock::given(method("POST"))
        .and(path_regex(".*streamGenerateContent"))
        .respond_with(ResponseTemplate::new(200).insert_header("content-type", "text/event-stream").set_body_string(sse(events)))
        .up_to_n_times(1)
        .mount(server)
        .await;
}

struct Rig {
    _dir: tempfile::TempDir,
    store: Store,
    gemini: Llm,
    server: MockServer,
    chat: String,
}

async fn rig() -> Rig {
    let dir = tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    store.save_key("AIzaTestKey123").unwrap();
    let server = MockServer::start().await;
    let gemini = Llm::new().with_base(ProviderId::Gemini, &server.uri());
    let chat = store.create_chat_in("gemini-2.5-flash", Effort::Medium, true).unwrap().id;
    Rig { _dir: dir, store, gemini, server, chat }
}

async fn run(r: &Rig, tools: &Fake, text: &str) -> (brikai_core::ChatView, Vec<(usize, Step)>, String) {
    let mut deltas = String::new();
    let mut steps: Vec<(usize, Step)> = vec![];
    let view = studio::send_studio_message(&r.store, &r.gemini, tools, &r.chat, text, &AtomicBool::new(false), &mut |d| deltas.push_str(d), &mut |i, s| steps.push((i, s.clone())))
        .await
        .unwrap();
    (view, steps, deltas)
}

#[tokio::test]
async fn reads_then_edits_with_the_diff_and_the_hash_it_read() {
    let r = rig().await;
    script(&r.server, &[call_event("read_script", json!({ "path": "ServerScriptService/Coins" }), "sig-1")]).await;
    script(&r.server, &[call_event("update_script", json!({ "path": "ServerScriptService/Coins", "source": "local coins = 0\ncoins += 2\nprint(coins)", "base_hash": "h1", "reason": "Count each coin twice" }), "sig-2")]).await;
    script(&r.server, &[text_event("Done. Press Ctrl+Z to undo.")]).await;

    let tools = Fake::new("h1", false);
    let (view, steps, deltas) = run(&r, &tools, "make coins worth two").await;

    assert_eq!(tools.names(), ["read_script", "read_script", "update_script"], "the edit re-reads the script to build its diff");
    let calls = tools.calls.lock().unwrap();
    let approval = calls[2].2.clone().expect("a change always carries an approval");
    assert_eq!(approval.kind, "edit");
    assert_eq!(approval.file, "ServerScriptService/Coins");
    assert_eq!(approval.summary, "Count each coin twice (+1 -1 lines)");
    let detail = approval.detail.unwrap();
    assert!(detail.contains("- coins += 1") && detail.contains("+ coins += 2"));
    assert!(calls[1].2.is_none(), "reading needs no approval");

    assert_eq!(deltas, "Done. Press Ctrl+Z to undo.");
    let reply = view.messages.last().unwrap();
    assert_eq!(reply.text, "Done. Press Ctrl+Z to undo.");
    assert_eq!(reply.steps.iter().map(|s| (s.tool.as_str(), s.status)).collect::<Vec<_>>(), [("read_script", StepStatus::Done), ("update_script", StepStatus::Done)]);
    assert_eq!(reply.steps[1].detail.as_deref(), Some("Count each coin twice (+1 -1 lines)"));
    // Each step is announced when it starts and when it ends, under the same index.
    assert_eq!(steps.iter().map(|(i, s)| (*i, s.status)).collect::<Vec<_>>(), [(0, StepStatus::Running), (0, StepStatus::Done), (1, StepStatus::Running), (1, StepStatus::Done)]);

    // The requests: tools offered, a Studio prompt, results and the model's signatures sent back.
    let reqs = r.server.received_requests().await.unwrap();
    assert_eq!(reqs.len(), 3);
    let third: Value = serde_json::from_slice(&reqs[2].body).unwrap();
    assert!(third["tools"][0]["functionDeclarations"].is_array());
    assert!(third["systemInstruction"]["parts"][0]["text"].as_str().unwrap().contains("Read before you write"));
    let s = third.to_string();
    assert!(s.contains("functionResponse") && s.contains("sig-1") && s.contains("sig-2"), "raw model parts are echoed back");
}

#[tokio::test]
async fn a_declined_change_is_reported_to_the_model_and_marked_in_the_chat() {
    let r = rig().await;
    script(&r.server, &[call_event("update_script", json!({ "path": "A/B", "source": "x", "base_hash": "h1" }), "s")]).await;
    script(&r.server, &[text_event("Okay, I won't change it.")]).await;
    let tools = Fake::new("h1", true);
    let (view, _, _) = run(&r, &tools, "change it").await;
    let step = &view.messages.last().unwrap().steps[0];
    assert_eq!(step.status, StepStatus::Denied);
    let reqs = r.server.received_requests().await.unwrap();
    let second = String::from_utf8_lossy(&reqs[1].body).to_string();
    assert!(second.contains("Do not retry this change"));
}

#[tokio::test]
async fn an_edit_based_on_an_old_read_is_refused_before_the_person_is_asked() {
    let r = rig().await;
    script(&r.server, &[call_event("update_script", json!({ "path": "A/B", "source": "x", "base_hash": "old" }), "s")]).await;
    script(&r.server, &[text_event("I'll read it again.")]).await;
    let tools = Fake::new("new", false);
    let (view, _, _) = run(&r, &tools, "edit").await;
    assert_eq!(tools.names(), ["read_script"], "update_script must not run");
    let step = &view.messages.last().unwrap().steps[0];
    assert_eq!(step.status, StepStatus::Failed);
    assert!(step.detail.as_deref().unwrap().contains("changed since you read it"));
}

#[tokio::test]
async fn a_change_that_changes_nothing_or_lacks_a_hash_never_reaches_studio() {
    let r = rig().await;
    script(&r.server, &[call_event("update_script", json!({ "path": "A/B", "source": "local coins = 0\ncoins += 1\nprint(coins)", "base_hash": "h" }), "s")]).await;
    script(&r.server, &[call_event("update_script", json!({ "path": "A/B", "source": "y" }), "s")]).await;
    script(&r.server, &[text_event("ok")]).await;
    let tools = Fake::new("h", false);
    let (view, _, _) = run(&r, &tools, "edit").await;
    assert!(!tools.names().contains(&"update_script".to_string()));
    let steps = &view.messages.last().unwrap().steps;
    assert!(steps[0].detail.as_deref().unwrap().contains("identical"));
    assert!(steps[1].detail.as_deref().unwrap().contains("base_hash"));
}

#[tokio::test]
async fn a_new_script_shows_its_whole_source_as_added() {
    let r = rig().await;
    script(&r.server, &[call_event("create_script", json!({ "parent": "ServerScriptService/", "name": "Spawner", "class_name": "Script", "source": "print(1)\nprint(2)", "reason": "Spawn coins" }), "s")]).await;
    script(&r.server, &[text_event("Created.")]).await;
    let tools = Fake::new("h", false);
    let (view, _, _) = run(&r, &tools, "add a spawner").await;
    let a = tools.calls.lock().unwrap()[0].2.clone().unwrap();
    assert_eq!((a.kind.as_str(), a.file.as_str()), ("create", "ServerScriptService/Spawner"));
    assert_eq!(a.summary, "Spawn coins (Script with 2 lines)");
    assert_eq!(a.detail.as_deref(), Some("+ print(1)\n+ print(2)"));
    assert_eq!(view.messages.last().unwrap().steps[0].target, "ServerScriptService/Spawner");
}

#[tokio::test]
async fn a_model_that_never_stops_calling_tools_is_cut_off() {
    let r = rig().await;
    Mock::given(method("POST"))
        .and(path_regex(".*streamGenerateContent"))
        .respond_with(ResponseTemplate::new(200).insert_header("content-type", "text/event-stream").set_body_string(sse(&[call_event("get_selection", json!({}), "s")])))
        .mount(&r.server)
        .await;
    let tools = Fake::new("h", false);
    let (view, _, _) = run(&r, &tools, "loop").await;
    let last = view.messages.last().unwrap();
    assert!(last.error && last.text.contains("too many steps"));
    assert_eq!(tools.calls.lock().unwrap().len(), 15, "the last turn's calls are not run");
}

#[tokio::test]
async fn an_api_error_keeps_the_steps_already_taken() {
    let r = rig().await;
    script(&r.server, &[call_event("get_selection", json!({}), "s")]).await;
    Mock::given(method("POST")).and(path_regex(".*streamGenerateContent")).respond_with(ResponseTemplate::new(429).set_body_json(json!({ "error": { "message": "quota" } }))).mount(&r.server).await;
    let (view, _, _) = run(&r, &Fake::new("h", false), "look").await;
    let last = view.messages.last().unwrap();
    assert!(last.error && last.text.contains("rate limit"));
    assert_eq!(last.steps.len(), 1);
}

#[test]
fn earlier_studio_actions_are_remembered_in_the_next_request() {
    let dir = tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let mut c = store.create_chat_in("gemini-2.5-flash", Effort::Medium, true).unwrap();
    c.messages.push(Message { id: "1".into(), role: Role::User, text: "fix".into(), ts: 1, error: false, steps: vec![] });
    c.messages.push(Message {
        id: "2".into(),
        role: Role::Model,
        text: "Fixed.".into(),
        ts: 2,
        error: false,
        steps: vec![
            Step { tool: "update_script".into(), target: "A/B".into(), status: StepStatus::Done, detail: None },
            Step { tool: "update_script".into(), target: "A/C".into(), status: StepStatus::Denied, detail: None },
        ],
    });
    let body = build_request_with(&c, &[], "sys").to_string();
    assert!(body.contains("update_script A/B") && body.contains("update_script A/C (declined by the user)"));
}

#[tokio::test]
async fn a_studio_run_adds_up_every_request_and_the_chat_keeps_the_last_context_size() {
    let r = rig().await;
    let with_usage = |mut ev: Value, p: u64, o: u64| {
        ev["usageMetadata"] = json!({ "promptTokenCount": p, "candidatesTokenCount": o, "thoughtsTokenCount": 3 });
        ev
    };
    script(&r.server, &[with_usage(call_event("get_selection", json!({}), "s1"), 1000, 10)]).await;
    script(&r.server, &[with_usage(text_event("Nothing selected."), 1100, 20)]).await;

    let tools = Fake::new("h", false);
    let (view, _, _) = run(&r, &tools, "what is selected?").await;

    assert_eq!(view.last_usage, Some(brikai_core::Usage { prompt: 1100, output: 20, thoughts: 3 }), "the last request shows how big the context got");
    let report = r.store.usage_report(brikai_core::store::now_ms(), 1, 0);
    assert_eq!(report.total.requests, 1, "one run is one record");
    assert_eq!((report.total.prompt, report.total.output, report.total.thoughts), (2100, 30, 6), "but every request in it was billed");
}
