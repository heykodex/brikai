use brikai_bridge::*;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Rig {
    bridge: Bridge,
    base: String,
    http: reqwest::Client,
    time: Arc<AtomicU64>,
}

async fn rig() -> Rig {
    let time = Arc::new(AtomicU64::new(1_000_000));
    let t = time.clone();
    let bridge = Bridge::with_clock("0.1.0", Arc::new(move || t.load(Ordering::SeqCst)));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = bridge.serve(listener);
    Rig { bridge, base: format!("http://127.0.0.1:{port}"), http: reqwest::Client::new(), time }
}

impl Rig {
    fn advance(&self, ms: u64) {
        self.time.fetch_add(ms, Ordering::SeqCst);
    }

    async fn get(&self, path: &str, token: Option<&str>) -> (u16, Value) {
        let mut r = self.http.get(format!("{}{path}", self.base));
        if let Some(t) = token {
            r = r.bearer_auth(t);
        }
        let resp = r.send().await.unwrap();
        (resp.status().as_u16(), resp.json().await.unwrap_or(Value::Null))
    }

    async fn post(&self, path: &str, token: Option<&str>, body: Value) -> (u16, Value) {
        let mut r = self.http.post(format!("{}{path}", self.base)).json(&body);
        if let Some(t) = token {
            r = r.bearer_auth(t);
        }
        let resp = r.send().await.unwrap();
        (resp.status().as_u16(), resp.json().await.unwrap_or(Value::Null))
    }

    /// Full pairing as the plugin and the person would do it. Returns the session token.
    async fn pair(&self) -> String {
        let (code, v) = self.post("/v1/pair", None, json!({ "pluginVersion": "0.1.0", "studio": { "placeName": "Coin Rush", "placeId": 42, "studioVersion": "0.700" } })).await;
        assert_eq!(code, 200);
        let id = v["pairingId"].as_str().unwrap().to_string();
        self.bridge.resolve_pairing(&id, true).unwrap();
        let (_, st) = self.get(&format!("/v1/pair/{id}"), None).await;
        assert_eq!(st["status"], "approved");
        self.advance(5_000); // clear the pairing rate limit for the next pair() in a test
        st["token"].as_str().unwrap().to_string()
    }
}

#[tokio::test]
async fn hello_needs_no_login_and_names_the_app() {
    let r = rig().await;
    let (code, v) = r.get("/v1/hello", None).await;
    assert_eq!(code, 200);
    assert_eq!((v["app"].as_str(), v["appKind"].as_str(), v["protocol"].as_u64()), (Some("brikai"), Some("desktop"), Some(1)));
}

#[tokio::test]
async fn pairing_needs_the_person_to_approve_in_the_app() {
    let r = rig().await;
    let (_, v) = r.post("/v1/pair", None, json!({ "pluginVersion": "0.1.0", "studio": { "placeName": "Coin Rush" } })).await;
    let id = v["pairingId"].as_str().unwrap();
    let code = v["code"].as_str().unwrap();
    assert_eq!(code.len(), 4);

    // The plugin keeps waiting, and has no token yet.
    let (_, st) = r.get(&format!("/v1/pair/{id}"), None).await;
    assert_eq!(st, json!({ "status": "pending" }));
    assert_eq!(r.get("/v1/status", Some("guess")).await.0, 401);

    // The app sees the same code and the Studio place name.
    let snap = r.bridge.snapshot();
    let p = snap.pairing.unwrap();
    assert_eq!((p.code.as_str(), p.studio.place_name.as_str()), (code, "Coin Rush"));
    assert!(snap.session.is_none());

    r.bridge.resolve_pairing(id, true).unwrap();
    let (_, st) = r.get(&format!("/v1/pair/{id}"), None).await;
    let token = st["token"].as_str().unwrap();
    let (code, status) = r.get("/v1/status", Some(token)).await;
    assert_eq!(code, 200);
    assert_eq!(status["session"]["appKind"], "desktop");
    assert_eq!(status["session"]["connectionType"], "local");
    assert!(status["session"]["id"].as_str().unwrap().starts_with("bk-"));
    assert!(r.bridge.snapshot().pairing.is_none(), "the request disappears once answered");
}

#[tokio::test]
async fn a_denied_pairing_gives_no_token() {
    let r = rig().await;
    let (_, v) = r.post("/v1/pair", None, json!({})).await;
    let id = v["pairingId"].as_str().unwrap();
    r.bridge.resolve_pairing(id, false).unwrap();
    let (_, st) = r.get(&format!("/v1/pair/{id}"), None).await;
    assert_eq!(st, json!({ "status": "denied" }));
    assert!(r.bridge.snapshot().session.is_none());
    assert_eq!(r.bridge.resolve_pairing(id, true), Err(BridgeError::NotPending), "answered requests cannot be answered again");
}

#[tokio::test]
async fn an_unanswered_pairing_expires() {
    let r = rig().await;
    let (_, v) = r.post("/v1/pair", None, json!({})).await;
    let id = v["pairingId"].as_str().unwrap().to_string();
    r.advance(PAIRING_TTL_MS + 1);
    assert!(r.bridge.snapshot().pairing.is_none());
    let (_, st) = r.get(&format!("/v1/pair/{id}"), None).await;
    assert_eq!(st["status"], "expired");
    assert_eq!(r.bridge.resolve_pairing(&id, true), Err(BridgeError::NotPending));
}

#[tokio::test]
async fn pairing_requests_are_rate_limited_and_a_new_one_replaces_the_old() {
    let r = rig().await;
    let (a, first) = r.post("/v1/pair", None, json!({})).await;
    assert_eq!(a, 200);
    assert_eq!(r.post("/v1/pair", None, json!({})).await.0, 429);
    r.advance(2_000);
    let (b, second) = r.post("/v1/pair", None, json!({})).await;
    assert_eq!(b, 200);
    let old = first["pairingId"].as_str().unwrap();
    assert_eq!(r.get(&format!("/v1/pair/{old}"), None).await.1["status"], "expired");
    assert_eq!(r.bridge.snapshot().pairing.unwrap().id, second["pairingId"].as_str().unwrap());
}

#[tokio::test]
async fn browsers_and_foreign_hosts_are_refused() {
    let r = rig().await;
    let with_origin = r.http.get(format!("{}/v1/hello", r.base)).header("Origin", "https://evil.example").send().await.unwrap();
    assert_eq!(with_origin.status(), 403);
    let wrong_host = r.http.get(format!("{}/v1/hello", r.base)).header("Host", "evil.example").send().await.unwrap();
    assert_eq!(wrong_host.status(), 403);
    let localhost = r.http.get(format!("{}/v1/hello", r.base)).header("Host", format!("localhost:{}", r.bridge.port().unwrap())).send().await.unwrap();
    assert_eq!(localhost.status(), 200);
}

#[tokio::test]
async fn status_long_poll_wakes_on_change_and_times_out_quietly() {
    let r = rig().await;
    let token = r.pair().await;
    let (_, now) = r.get("/v1/status", Some(&token)).await;
    let rev = now["rev"].as_u64().unwrap();

    let b = r.bridge.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(150)).await;
        b.set_agent_model(Some("gemini-2.5-pro".into()));
    });
    let started = Instant::now();
    let (_, v) = r.get(&format!("/v1/status?since={rev}&wait=10"), Some(&token)).await;
    assert!(started.elapsed() < Duration::from_secs(5), "woke early");
    assert_eq!(v["agent"]["model"], "gemini-2.5-pro");

    let rev = v["rev"].as_u64().unwrap();
    let started = Instant::now();
    let (code, v) = r.get(&format!("/v1/status?since={rev}&wait=1"), Some(&token)).await;
    assert_eq!(code, 200);
    assert!(started.elapsed() >= Duration::from_millis(900), "held the request open");
    assert_eq!(v["rev"].as_u64().unwrap(), rev);
}

#[tokio::test]
async fn agent_status_counts_each_file_once_and_keeps_the_latest_five() {
    let r = rig().await;
    for f in ["A", "B", "A", "C", "D", "E", "F"] {
        r.bridge.begin_edit(f);
        assert_eq!(r.bridge.snapshot().agent.current_file.as_deref(), Some(f));
        assert_eq!(r.bridge.snapshot().agent.state, AgentState::Working);
        r.bridge.end_edit();
    }
    let a = r.bridge.snapshot().agent;
    assert_eq!(a.files_edited, 6, "A edited twice still counts once");
    assert_eq!(a.recent_files, vec!["F", "E", "D", "C", "A"]);
    assert_eq!((a.current_file, a.state), (None, AgentState::Idle));
}

#[tokio::test]
async fn permission_is_shown_in_studio_and_either_side_can_answer() {
    let r = rig().await;
    assert_eq!(r.bridge.request_permission("edit", Some("A"), "x"), Err(BridgeError::NoSession));
    let token = r.pair().await;

    // Answered from Studio.
    let id = r.bridge.request_permission("edit", Some("ServerScriptService.CoinService"), "Fix double counting").unwrap();
    assert_eq!(r.bridge.request_permission("edit", None, "second"), Err(BridgeError::Busy));
    let (_, st) = r.get("/v1/status", Some(&token)).await;
    assert_eq!(st["permission"]["id"], id.as_str());
    assert_eq!(st["permission"]["file"], "ServerScriptService.CoinService");
    assert_eq!(st["agent"]["state"], "waiting");
    let waiter = { let b = r.bridge.clone(); let id = id.clone(); tokio::spawn(async move { b.wait_permission(&id, Duration::from_secs(5)).await }) };
    let (code, _) = r.post(&format!("/v1/permission/{id}"), Some(&token), json!({ "decision": "allow" })).await;
    assert_eq!(code, 200);
    assert_eq!(waiter.await.unwrap(), Decision::Allow);
    assert_eq!(r.bridge.snapshot().agent.state, AgentState::Working);
    // First answer wins.
    assert_eq!(r.post(&format!("/v1/permission/{id}"), Some(&token), json!({ "decision": "deny" })).await.0, 409);
    assert_eq!(r.post("/v1/permission/x", Some(&token), json!({ "decision": "maybe" })).await.0, 400);

    // Answered from the app.
    let id2 = r.bridge.request_permission("edit", None, "Another").unwrap();
    let waiter = { let b = r.bridge.clone(); let id = id2.clone(); tokio::spawn(async move { b.wait_permission(&id, Duration::from_secs(5)).await }) };
    assert!(r.bridge.resolve_permission(&id2, Decision::Deny));
    assert_eq!(waiter.await.unwrap(), Decision::Deny);
    assert!(!r.bridge.resolve_permission(&id2, Decision::Allow));
    assert!(r.bridge.snapshot().permission.is_none());
}

#[tokio::test]
async fn an_unanswered_permission_is_withdrawn_after_the_timeout() {
    let r = rig().await;
    r.pair().await;
    let id = r.bridge.request_permission("edit", None, "x").unwrap();
    assert_eq!(r.bridge.wait_permission(&id, Duration::from_millis(100)).await, Decision::TimedOut);
    assert!(r.bridge.snapshot().permission.is_none());
}

#[tokio::test]
async fn permission_requires_a_valid_token() {
    let r = rig().await;
    r.pair().await;
    let id = r.bridge.request_permission("edit", None, "x").unwrap();
    assert_eq!(r.post(&format!("/v1/permission/{id}"), Some("wrong"), json!({ "decision": "allow" })).await.0, 401);
    assert_eq!(r.post(&format!("/v1/permission/{id}"), None, json!({ "decision": "allow" })).await.0, 401);
    assert!(r.bridge.snapshot().permission.is_some());
}

#[tokio::test]
async fn disconnecting_ends_the_session_from_either_side() {
    let r = rig().await;
    let token = r.pair().await;
    assert_eq!(r.post("/v1/disconnect", Some("nope"), json!({})).await.0, 401);
    assert_eq!(r.post("/v1/disconnect", Some(&token), json!({})).await.0, 200);
    assert_eq!(r.get("/v1/status", Some(&token)).await.0, 401);
    assert!(r.bridge.snapshot().session.is_none());

    let token = r.pair().await;
    let id = r.bridge.request_permission("edit", None, "x").unwrap();
    r.bridge.disconnect();
    assert_eq!(r.get("/v1/status", Some(&token)).await.0, 401);
    assert_eq!(r.bridge.wait_permission(&id, Duration::from_millis(50)).await, Decision::Deny, "a pending request is denied, not left hanging");
}

#[tokio::test]
async fn a_new_approval_replaces_the_old_session() {
    let r = rig().await;
    let first = r.pair().await;
    let second = r.pair().await;
    assert_eq!(r.get("/v1/status", Some(&first)).await.0, 401);
    assert_eq!(r.get("/v1/status", Some(&second)).await.0, 200);
}

#[tokio::test]
async fn a_silent_plugin_shows_as_offline_and_recovers_when_it_returns() {
    let r = rig().await;
    let token = r.pair().await;
    assert!(r.bridge.snapshot().session.unwrap().online);
    r.advance(ONLINE_MS + 1_000);
    assert!(!r.bridge.snapshot().session.unwrap().online);
    let before = r.bridge.snapshot().rev;
    assert_eq!(r.get("/v1/ping", Some(&token)).await.0, 200);
    let snap = r.bridge.snapshot();
    assert!(snap.session.unwrap().online);
    assert!(snap.rev > before, "the app is told the plugin is back");
}

#[tokio::test]
async fn start_skips_ports_that_are_taken() {
    let blocker = tokio::net::TcpListener::bind(("127.0.0.1", FIRST_PORT)).await;
    let b = Bridge::new("0.1.0");
    let port = b.start().await.unwrap();
    assert!((FIRST_PORT..=LAST_PORT).contains(&port));
    if blocker.is_ok() {
        assert_ne!(port, FIRST_PORT);
    }
}

// ---- tools -----------------------------------------------------------------------------------------------------------

/// Plays the plugin: takes one job, checks it, and answers.
async fn plugin_answers(base: String, token: String, reply: Value) -> Value {
    let http = reqwest::Client::new();
    let r: Value = http.get(format!("{base}/v1/commands?wait=5")).bearer_auth(&token).send().await.unwrap().json().await.unwrap();
    let cmd = r["command"].clone();
    assert!(cmd["id"].is_string(), "the plugin should have received a job: {r}");
    let id = cmd["id"].as_str().unwrap();
    let ok = http.post(format!("{base}/v1/results/{id}")).bearer_auth(&token).json(&reply).send().await.unwrap();
    assert_eq!(ok.status(), 200);
    cmd
}

fn approval(file: &str) -> Approval {
    Approval { kind: "edit".into(), file: file.into(), summary: "+1 -1 lines".into(), detail: Some("-old\n+new".into()) }
}

#[tokio::test]
async fn a_read_tool_reaches_the_plugin_and_returns_its_answer() {
    let r = rig().await;
    let token = r.pair().await;
    let plugin = tokio::spawn(plugin_answers(r.base.clone(), token, json!({ "ok": true, "value": { "children": ["ServerScriptService"] } })));
    let out = r.bridge.run_tool("list_tree", json!({ "path": "" }), None).await.unwrap();
    assert_eq!(out["children"][0], "ServerScriptService");
    let cmd = plugin.await.unwrap();
    assert_eq!(cmd["name"], "list_tree");
    assert_eq!(cmd["args"]["path"], "");
}

#[tokio::test]
async fn a_plugin_error_comes_back_as_a_readable_failure() {
    let r = rig().await;
    let token = r.pair().await;
    tokio::spawn(plugin_answers(r.base.clone(), token, json!({ "ok": false, "error": "No script at ServerScriptService/Nope." })));
    let err = r.bridge.run_tool("read_script", json!({ "path": "ServerScriptService/Nope" }), None).await.unwrap_err();
    assert_eq!(err, BridgeError::ToolFailed("No script at ServerScriptService/Nope.".into()));
}

#[tokio::test]
async fn nothing_is_sent_when_no_studio_is_connected() {
    let r = rig().await;
    assert_eq!(r.bridge.run_tool("list_tree", json!({}), None).await.unwrap_err(), BridgeError::NoSession);
}

#[tokio::test]
async fn unknown_tools_are_refused() {
    let r = rig().await;
    r.pair().await;
    assert!(matches!(r.bridge.run_tool("delete_everything", json!({}), None).await, Err(BridgeError::ToolFailed(_))));
}

#[tokio::test]
async fn a_change_without_an_approval_is_refused_and_never_sent() {
    let r = rig().await;
    let token = r.pair().await;
    for tool in ["update_script", "create_script"] {
        assert_eq!(r.bridge.run_tool(tool, json!({}), None).await.unwrap_err(), BridgeError::ApprovalRequired);
    }
    let (_, v) = r.get("/v1/commands?wait=0", Some(&token)).await;
    assert!(v["command"].is_null(), "no job should be waiting");
}

#[tokio::test]
async fn a_change_waits_for_the_person_and_then_runs() {
    let r = rig().await;
    let token = r.pair().await;
    let bridge = r.bridge.clone();
    let call = tokio::spawn(async move { bridge.run_tool("update_script", json!({ "path": "ServerScriptService/Coins", "source": "new" }), Some(approval("ServerScriptService/Coins"))).await });

    // The request appears for both sides, with the diff for the app only.
    let mut seen = None;
    for _ in 0..100 {
        if let Some(p) = r.bridge.snapshot().permission {
            seen = Some(p);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let req = seen.expect("a permission request should be open");
    assert_eq!(req.file.as_deref(), Some("ServerScriptService/Coins"));
    assert_eq!(req.detail.as_deref(), Some("-old\n+new"));
    let (_, status) = r.get("/v1/status", Some(&token)).await;
    assert_eq!(status["permission"]["file"], "ServerScriptService/Coins");
    assert!(status["permission"].get("detail").is_none(), "Studio does not get the diff");
    let (_, jobs) = r.get("/v1/commands?wait=0", Some(&token)).await;
    assert!(jobs["command"].is_null(), "nothing may be sent before the person allows it");

    let plugin = tokio::spawn(plugin_answers(r.base.clone(), token.clone(), json!({ "ok": true, "value": { "hash": "abc" } })));
    assert!(r.bridge.resolve_permission(&req.id, Decision::Allow));
    assert_eq!(call.await.unwrap().unwrap()["hash"], "abc");
    plugin.await.unwrap();

    let snap = r.bridge.snapshot();
    assert_eq!(snap.agent.files_edited, 1);
    assert_eq!(snap.agent.recent_files, vec!["ServerScriptService/Coins".to_string()]);
    assert!(snap.agent.current_file.is_none());
}

#[tokio::test]
async fn studio_can_answer_the_permission_request_too() {
    let r = rig().await;
    let token = r.pair().await;
    let bridge = r.bridge.clone();
    let call = tokio::spawn(async move { bridge.run_tool("create_script", json!({}), Some(approval("ServerScriptService/New"))).await });
    let mut id = None;
    for _ in 0..100 {
        if let Some(p) = r.bridge.snapshot().permission {
            id = Some(p.id);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let id = id.unwrap();
    let plugin = tokio::spawn(plugin_answers(r.base.clone(), token.clone(), json!({ "ok": true, "value": {} })));
    let (code, _) = r.post(&format!("/v1/permission/{id}"), Some(&token), json!({ "decision": "allow" })).await;
    assert_eq!(code, 200);
    call.await.unwrap().unwrap();
    plugin.await.unwrap();
}

#[tokio::test]
async fn a_denied_change_is_never_sent_and_is_not_counted() {
    let r = rig().await;
    let token = r.pair().await;
    let bridge = r.bridge.clone();
    let call = tokio::spawn(async move { bridge.run_tool("update_script", json!({}), Some(approval("ServerScriptService/Coins"))).await });
    let mut id = None;
    for _ in 0..100 {
        if let Some(p) = r.bridge.snapshot().permission {
            id = Some(p.id);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    r.bridge.resolve_permission(&id.unwrap(), Decision::Deny);
    assert_eq!(call.await.unwrap().unwrap_err(), BridgeError::Denied);
    let (_, jobs) = r.get("/v1/commands?wait=0", Some(&token)).await;
    assert!(jobs["command"].is_null());
    let snap = r.bridge.snapshot();
    assert_eq!(snap.agent.files_edited, 0);
    assert!(snap.agent.current_file.is_none());
}

#[tokio::test]
async fn an_unanswered_request_times_out_without_changing_anything() {
    let r = rig().await;
    r.pair().await;
    let err = r.bridge.run_tool_within("update_script", json!({}), Some(approval("A/B")), Duration::from_millis(150)).await.unwrap_err();
    assert_eq!(err, BridgeError::PermissionTimedOut);
    assert!(r.bridge.snapshot().permission.is_none(), "the request is withdrawn");
}

#[tokio::test]
async fn a_failed_change_is_not_counted_as_edited() {
    let r = rig().await;
    let token = r.pair().await;
    let bridge = r.bridge.clone();
    let call = tokio::spawn(async move { bridge.run_tool("update_script", json!({}), Some(approval("A/B"))).await });
    let mut id = None;
    for _ in 0..100 {
        if let Some(p) = r.bridge.snapshot().permission {
            id = Some(p.id);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let plugin = tokio::spawn(plugin_answers(r.base.clone(), token, json!({ "ok": false, "error": "The script changed since Brik read it." })));
    r.bridge.resolve_permission(&id.unwrap(), Decision::Allow);
    assert!(matches!(call.await.unwrap(), Err(BridgeError::ToolFailed(_))));
    plugin.await.unwrap();
    assert_eq!(r.bridge.snapshot().agent.files_edited, 0);
}

#[tokio::test]
async fn disconnecting_fails_a_job_that_is_waiting() {
    let r = rig().await;
    r.pair().await;
    let bridge = r.bridge.clone();
    let call = tokio::spawn(async move { bridge.run_tool("list_tree", json!({}), None).await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    r.bridge.disconnect();
    assert_eq!(call.await.unwrap().unwrap_err(), BridgeError::ToolDisconnected);
}

#[tokio::test]
async fn job_routes_need_a_valid_login() {
    let r = rig().await;
    let (code, _) = r.get("/v1/commands?wait=0", None).await;
    assert_eq!(code, 401);
    let (code, _) = r.post("/v1/results/job-x", Some("nope"), json!({ "ok": true })).await;
    assert_eq!(code, 401);
    let token = r.pair().await;
    let (code, _) = r.post("/v1/results/job-unknown", Some(&token), json!({ "ok": true })).await;
    assert_eq!(code, 404);
}

#[tokio::test]
async fn a_second_bot_waits_its_turn_instead_of_failing() {
    let r = rig().await;
    let token = r.pair().await;
    let first = {
        let b = r.bridge.clone();
        tokio::spawn(async move { b.run_tool("update_script", json!({}), Some(approval("A/First"))).await })
    };
    let mut id1 = None;
    for _ in 0..100 {
        if let Some(p) = r.bridge.snapshot().permission {
            id1 = Some(p.id);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let id1 = id1.expect("the first request is shown");
    let second = {
        let b = r.bridge.clone();
        tokio::spawn(async move { b.run_tool("update_script", json!({}), Some(approval("B/Second"))).await })
    };
    tokio::time::sleep(Duration::from_millis(400)).await;
    let shown = r.bridge.snapshot().permission.unwrap();
    assert_eq!(shown.file.as_deref(), Some("A/First"), "only one request is on screen, and it is still the first");
    assert!(!second.is_finished(), "the second one is waiting, not failed");

    let plugin = tokio::spawn(plugin_answers(r.base.clone(), token.clone(), json!({ "ok": true, "value": {} })));
    r.bridge.resolve_permission(&id1, Decision::Allow);
    first.await.unwrap().unwrap();
    plugin.await.unwrap();

    let mut id2 = None;
    for _ in 0..100 {
        if let Some(p) = r.bridge.snapshot().permission {
            id2 = Some(p);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let p2 = id2.expect("the second request now appears");
    assert_eq!(p2.file.as_deref(), Some("B/Second"));
    r.bridge.resolve_permission(&p2.id, Decision::Deny);
    assert_eq!(second.await.unwrap().unwrap_err(), BridgeError::Denied);
}

#[tokio::test]
async fn a_request_that_never_gets_its_turn_times_out_cleanly() {
    let r = rig().await;
    r.pair().await;
    let b = r.bridge.clone();
    let _held = tokio::spawn(async move { b.run_tool("update_script", json!({}), Some(approval("A/Held"))).await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    let err = r.bridge.run_tool_within("update_script", json!({}), Some(approval("B/Late")), Duration::from_millis(300)).await.unwrap_err();
    assert_eq!(err, BridgeError::PermissionTimedOut);
    assert_eq!(r.bridge.snapshot().permission.unwrap().file.as_deref(), Some("A/Held"), "the first request is untouched");
}

#[tokio::test]
async fn the_agent_card_can_name_the_bot() {
    let r = rig().await;
    r.pair().await;
    r.bridge.set_agent_name("Pixel");
    assert_eq!(r.bridge.snapshot().agent.name, "Pixel");
}
