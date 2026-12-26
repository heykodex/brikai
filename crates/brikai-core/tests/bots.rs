use brikai_core::gemini::{bot_prompt, build_request_with};
use brikai_core::{engine, Effort, Error, Llm, ProviderId, Store, Usage, UsageRecord, KODEX_ID};
use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;
use tempfile::tempdir;
use wiremock::matchers::{method, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn store() -> (tempfile::TempDir, Store) {
    let d = tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    (d, s)
}

const PNG: &str = "data:image/png;base64,iVBORw0KGgo=";

// ---- bots ------------------------------------------------------------------------------------------------------------

#[test]
fn everyone_starts_with_kodex_who_does_everything() {
    let (_d, s) = store();
    let bots = s.list_bots();
    assert_eq!(bots.len(), 1);
    assert_eq!((bots[0].id.as_str(), bots[0].name.as_str(), bots[0].builtin), (KODEX_ID, "Kodex", true));
    assert!(bots[0].speciality.is_empty(), "no speciality means it does everything");
}

#[test]
fn kodex_cannot_be_deleted_and_only_its_picture_can_change() {
    let (_d, s) = store();
    assert!(matches!(s.delete_bot(KODEX_ID), Err(Error::Invalid(_))));
    let k = s.update_bot(KODEX_ID, "Renamed", "only cats", Some(PNG.into())).unwrap();
    assert_eq!(k.name, "Kodex");
    assert!(k.speciality.is_empty());
    assert_eq!(k.image.as_deref(), Some(PNG));
    assert_eq!(s.list_bots()[0].image.as_deref(), Some(PNG), "kept on disk");
}

#[test]
fn bots_can_be_made_changed_and_deleted() {
    let (_d, s) = store();
    let b = s.create_bot("  Pixel   Pal ", " UI work ", Some(PNG.into())).unwrap();
    assert_eq!(b.name, "Pixel Pal");
    assert_eq!(b.speciality, "UI work");
    assert!(!b.builtin);
    assert_eq!(s.list_bots().len(), 2);
    assert_eq!(s.list_bots()[1].id, b.id, "Kodex first, then the bots made, oldest first");

    let b2 = s.update_bot(&b.id, "Pixel", "GUI and animation", None).unwrap();
    assert_eq!((b2.name.as_str(), b2.speciality.as_str(), b2.image.clone()), ("Pixel", "GUI and animation", None));
    s.delete_bot(&b.id).unwrap();
    assert_eq!(s.list_bots().len(), 1);
    assert!(matches!(s.delete_bot(&b.id), Err(Error::NotFound)));
}

#[test]
fn bot_names_pictures_and_limits_are_checked() {
    let (_d, s) = store();
    assert!(matches!(s.create_bot("   ", "", None), Err(Error::Invalid(_))));
    assert!(matches!(s.create_bot(&"x".repeat(31), "", None), Err(Error::Invalid(_))));
    assert!(matches!(s.create_bot("ok", &"y".repeat(1501), None), Err(Error::Invalid(_))));
    assert!(matches!(s.create_bot("kodex", "", None), Err(Error::Invalid(_))), "names are unique, ignoring case");
    s.create_bot("Scripter", "", None).unwrap();
    assert!(matches!(s.create_bot("SCRIPTER", "", None), Err(Error::Invalid(_))));
    assert!(matches!(s.create_bot("a", "", Some("data:text/html;base64,PHNjcmlwdD4=".into())), Err(Error::Invalid(_))), "only pictures");
    assert!(matches!(s.create_bot("b", "", Some("data:image/svg+xml;base64,AAAA".into())), Err(Error::Invalid(_))), "no svg, it can carry script");
    assert!(matches!(s.create_bot("c", "", Some(format!("data:image/png;base64,{}", "A".repeat(260_000)))), Err(Error::Invalid(_))));
    assert!(matches!(s.create_bot("d", "", Some("data:image/png;base64,\"onerror=\"x".into())), Err(Error::Invalid(_))));
    for i in 0..18 {
        s.create_bot(&format!("bot {i}"), "", None).unwrap();
    }
    assert_eq!(s.list_bots().len(), 20);
    assert!(matches!(s.create_bot("one too many", "", None), Err(Error::Invalid(_))));
}

#[test]
fn each_bot_has_its_own_memory() {
    let (_d, s) = store();
    let ui = s.create_bot("UI", "interfaces", None).unwrap();
    s.add_memory("Kodex remembers this").unwrap();
    s.add_memory_for(&ui.id, "UI remembers this").unwrap();
    assert_eq!(s.list_memory().len(), 1);
    assert_eq!(s.list_memory_for(&ui.id)[0].text, "UI remembers this");
    assert_eq!(s.list_memory()[0].text, "Kodex remembers this");

    let id = s.list_memory_for(&ui.id)[0].id.clone();
    assert_eq!(s.delete_memory(&id).unwrap().len(), 1, "an id from another bot deletes nothing");
    assert!(s.delete_memory_for(&ui.id, &id).unwrap().is_empty());
    assert!(matches!(s.add_memory_for("not-a-bot", "x"), Err(Error::Invalid(_))));
    assert!(s.list_memory_for("../chats").is_empty(), "ids can't escape the folder");
}

#[test]
fn memory_from_before_bots_moves_to_kodex_once() {
    let d = tempdir().unwrap();
    std::fs::write(d.path().join("memory.json"), r#"[{"id":"m1","text":"old note","created":1}]"#).unwrap();
    let s = Store::open(d.path()).unwrap();
    assert_eq!(s.list_memory()[0].text, "old note");
    assert!(!d.path().join("memory.json").exists());
    s.add_memory("new note").unwrap();
    let again = Store::open(d.path()).unwrap();
    assert_eq!(again.list_memory().len(), 2, "reopening doesn't move anything twice");
}

#[test]
fn chats_belong_to_a_bot_and_move_to_kodex_when_it_is_deleted() {
    let (_d, s) = store();
    let b = s.create_bot("Scripter", "", None).unwrap();
    let c = s.create_chat_for(&b.id, "m", Effort::Low, false).unwrap();
    assert_eq!(c.bot_id, b.id);
    assert_eq!(s.list_chats()[0].bot_id, b.id);
    assert_eq!(s.create_chat("m", Effort::Low).unwrap().bot_id, KODEX_ID);
    assert!(matches!(s.create_chat_for("gone", "m", Effort::Low, false), Err(Error::Invalid(_))));

    s.add_memory_for(&b.id, "note").unwrap();
    s.delete_bot(&b.id).unwrap();
    assert_eq!(s.load_chat(&c.id).unwrap().bot_id, KODEX_ID, "the chat is kept");
    assert!(s.list_memory_for(&b.id).is_empty(), "the bot's memory goes with it");
}

#[test]
fn a_chat_saved_before_bots_belongs_to_kodex() {
    let (d, s) = store();
    let c = s.create_chat("m", Effort::Low).unwrap();
    let path = d.path().join("chats").join(format!("{}.json", c.id));
    let mut v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("botId");
    v.as_object_mut().unwrap().remove("lastUsage");
    std::fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
    assert_eq!(s.load_chat(&c.id).unwrap().bot_id, KODEX_ID);
}

#[test]
fn a_specialist_is_told_its_name_and_speciality_but_kodex_is_not() {
    let (_d, s) = store();
    let b = s.create_bot("Pixel", "Roblox GUI and tweens only", None).unwrap();
    let p = bot_prompt(&b, &[], false);
    assert!(p.contains("You are Pixel") && p.contains("Roblox GUI and tweens only"));
    let k = bot_prompt(&s.get_bot(KODEX_ID), &[], false);
    assert!(!k.contains("You are Kodex") && !k.contains("speciality"));
    let everything = s.create_bot("Generalist", "", None).unwrap();
    assert!(!bot_prompt(&everything, &[], false).contains("speciality"), "no speciality, no focus rule");
    assert_eq!(s.get_bot("deleted-bot").id, KODEX_ID, "an unknown bot falls back to Kodex");
}

fn sse_with_usage(text: &str, prompt: u64, out: u64, thoughts: u64) -> String {
    let a = json!({ "candidates": [{ "content": { "role": "model", "parts": [{ "text": text }] } }] });
    let b = json!({ "candidates": [{ "finishReason": "STOP" }], "usageMetadata": { "promptTokenCount": prompt, "candidatesTokenCount": out, "thoughtsTokenCount": thoughts, "totalTokenCount": prompt + out + thoughts } });
    format!("data: {a}\r\n\r\ndata: {b}\r\n\r\n")
}

async fn mock_reply(body: String) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path_regex(".*streamGenerateContent"))
        .respond_with(ResponseTemplate::new(200).insert_header("content-type", "text/event-stream").set_body_string(body))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn a_bot_chat_uses_that_bots_memory_and_speciality_and_nobody_elses() {
    let server = mock_reply(sse_with_usage("ok", 10, 2, 0)).await;
    let (_d, s) = store();
    s.save_key("k").unwrap();
    let b = s.create_bot("Pixel", "GUI only", None).unwrap();
    s.add_memory_for(&b.id, "Pixel's secret").unwrap();
    s.add_memory("Kodex's secret").unwrap();
    let chat = s.create_chat_for(&b.id, "gemini-2.5-flash", Effort::Low, false).unwrap();
    engine::send_message(&s, &Llm::new().with_base(ProviderId::Gemini, &server.uri()), &chat.id, "hi", &AtomicBool::new(false), &mut |_| {}).await.unwrap();

    let sent: Value = serde_json::from_slice(&server.received_requests().await.unwrap()[0].body).unwrap();
    let system = sent["systemInstruction"]["parts"][0]["text"].as_str().unwrap();
    assert!(system.contains("Pixel's secret") && system.contains("GUI only"));
    assert!(!system.contains("Kodex's secret"), "memory never leaks between bots");
}

// ---- usage -----------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn google_token_counts_are_kept_on_the_chat_and_in_the_ledger() {
    let server = mock_reply(sse_with_usage("hello", 1200, 30, 400)).await;
    let (_d, s) = store();
    s.save_key("k").unwrap();
    let chat = s.create_chat("gemini-2.5-flash", Effort::Low).unwrap();
    let view = engine::send_message(&s, &Llm::new().with_base(ProviderId::Gemini, &server.uri()), &chat.id, "hi", &AtomicBool::new(false), &mut |_| {}).await.unwrap();

    assert_eq!(view.last_usage, Some(Usage { prompt: 1200, output: 30, thoughts: 400 }));
    let r = s.usage_report(brikai_core::store::now_ms(), 7, 0);
    assert_eq!((r.total.requests, r.total.prompt, r.total.output, r.total.thoughts, r.total.total), (1, 1200, 30, 400, 1630));
    assert_eq!(r.by_model[0].key, "gemini-2.5-flash");
    assert_eq!(r.by_bot[0].label, "Kodex");
}

#[tokio::test]
async fn a_failed_request_costs_nothing_in_the_ledger() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(ResponseTemplate::new(429).set_body_json(json!({ "error": { "message": "quota" } }))).mount(&server).await;
    let (_d, s) = store();
    s.save_key("k").unwrap();
    let chat = s.create_chat("gemini-2.5-flash", Effort::Low).unwrap();
    engine::send_message(&s, &Llm::new().with_base(ProviderId::Gemini, &server.uri()), &chat.id, "hi", &AtomicBool::new(false), &mut |_| {}).await.unwrap();
    assert_eq!(s.usage_report(brikai_core::store::now_ms(), 7, 0).total.requests, 0);
}

fn rec(ts: u64, bot: &str, model: &str, p: u64, o: u64) -> UsageRecord {
    UsageRecord { ts, bot_id: bot.into(), chat_id: "c".into(), model: model.into(), provider: Default::default(), studio: false, usage: Usage { prompt: p, output: o, thoughts: 0 } }
}

const DAY: u64 = 86_400_000;

#[test]
fn the_report_groups_by_day_model_and_bot_in_the_persons_own_time_zone() {
    let (_d, s) = store();
    let pixel = s.create_bot("Pixel", "", None).unwrap();
    // 2024-01-10 12:00 UTC is day 19732. Karachi is UTC+5 (300 minutes).
    let noon = 19_732 * DAY + 12 * 3_600_000;
    s.record_usage(&rec(noon, KODEX_ID, "m1", 100, 10)).unwrap();
    s.record_usage(&rec(noon + 1000, &pixel.id, "m2", 50, 5)).unwrap();
    s.record_usage(&rec(noon - 3 * DAY, KODEX_ID, "m1", 7, 1)).unwrap();
    s.record_usage(&rec(noon - 40 * DAY, KODEX_ID, "m1", 999, 999)).unwrap();
    s.record_usage(&rec(noon, "deleted", "m1", 0, 0)).unwrap();

    let r = s.usage_report(noon + 60_000, 7, 300);
    assert_eq!(r.days.len(), 7);
    assert_eq!(r.days.last().unwrap().date, "2024-01-10");
    assert_eq!(r.days.first().unwrap().date, "2024-01-04");
    assert_eq!(r.days.last().unwrap().totals.total, 165);
    assert_eq!(r.days.iter().filter(|d| d.totals.requests == 0).count(), 5, "quiet days are still listed");
    assert_eq!(r.total.requests, 3, "the old record and the empty one are left out");
    assert_eq!(r.total.total, 173);
    assert_eq!(r.by_model.iter().map(|g| (g.key.as_str(), g.totals.total)).collect::<Vec<_>>(), [("m1", 118), ("m2", 55)]);
    assert_eq!(r.by_bot[0].label, "Kodex");
    assert_eq!(r.by_bot[1].label, "Pixel");

    s.delete_bot(&pixel.id).unwrap();
    assert!(s.usage_report(noon + 60_000, 7, 300).by_bot.iter().any(|g| g.label == "A deleted bot"), "old usage keeps counting after a bot is deleted");
    assert_eq!(s.usage_report(noon + 60_000, 90, 300).total.requests, 4, "a longer window includes the old record");
    s.clear_usage().unwrap();
    assert_eq!(s.usage_report(noon, 7, 300).total.requests, 0);
}

#[test]
fn a_damaged_ledger_line_is_skipped() {
    let (d, s) = store();
    s.record_usage(&rec(19_732 * DAY, KODEX_ID, "m", 5, 5)).unwrap();
    let mut f = std::fs::OpenOptions::new().append(true).open(d.path().join("usage.jsonl")).unwrap();
    std::io::Write::write_all(&mut f, b"not json\n").unwrap();
    s.record_usage(&rec(19_732 * DAY, KODEX_ID, "m", 1, 1)).unwrap();
    assert_eq!(s.usage_report(19_732 * DAY, 3, 0).total.total, 12);
}

// ---- context ---------------------------------------------------------------------------------------------------------

#[test]
fn context_report_splits_the_next_request_into_its_parts() {
    let (_d, s) = store();
    let b = s.create_bot("Pixel", "GUI", None).unwrap();
    s.add_memory_for(&b.id, &"m".repeat(400)).unwrap();
    let chat = s.create_chat_for(&b.id, "gemini-2.5-flash", Effort::Low, false).unwrap();
    s.add_file(&chat.id, "Coins.lua", "text/plain", "x".repeat(4000).as_bytes()).unwrap();
    let mut c = s.load_chat(&chat.id).unwrap();
    c.messages.push(brikai_core::Message { id: "1".into(), role: brikai_core::Role::User, text: "y".repeat(800), ts: 1, error: false, steps: vec![] });
    c.messages.push(brikai_core::Message { id: "2".into(), role: brikai_core::Role::Model, text: "boom".into(), ts: 2, error: true, steps: vec![] });
    s.save_chat(&c).unwrap();

    let r = s.context_report(&chat.id).unwrap();
    let get = |k: &str| r.parts.iter().find(|p| p.kind == k).map(|p| p.tokens);
    assert_eq!(r.bot_name, "Pixel");
    let mem = get("memory").unwrap();
    assert!((100..=130).contains(&mem), "400 characters plus the short line that introduces them, got {mem}");
    assert_eq!(get("conversation"), Some(200), "an error message is never sent, so it isn't counted");
    assert!(get("files").unwrap() >= 1000);
    assert!(get("instructions").unwrap() > 20);
    assert_eq!(get("tools"), None, "plain chats have no Studio tools");
    assert_eq!(r.estimated, r.parts.iter().map(|p| p.tokens).sum::<u64>());
    assert_eq!(r.files[0].name, "Coins.lua");
    assert!(!r.files[0].rough);
    assert_eq!(r.last_usage, None);
}

#[test]
fn studio_chats_include_the_tools_and_images_are_marked_rough() {
    let (_d, s) = store();
    let chat = s.create_chat_in("gemini-2.5-flash", Effort::Low, true).unwrap();
    s.add_file(&chat.id, "shot.png", "image/png", &[0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 0]).unwrap();
    let r = s.context_report(&chat.id).unwrap();
    assert!(r.parts.iter().any(|p| p.kind == "tools" && p.tokens > 100));
    assert!(r.files[0].rough);
    assert!(matches!(s.context_report("nope"), Err(Error::NotFound)));
}

#[test]
fn request_building_is_unchanged_for_kodex() {
    let (_d, s) = store();
    let chat = s.create_chat("gemini-2.5-flash", Effort::Low).unwrap();
    let a = build_request_with(&chat, &[], &bot_prompt(&s.get_bot(KODEX_ID), &[], false));
    let b = brikai_core::gemini::build_request(&chat, &[]);
    assert_eq!(a, b);
}
