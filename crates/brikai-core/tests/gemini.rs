use brikai_core::gemini::{build_request, thinking_config, SseParser};
use brikai_core::{engine, Chat, Effort, Error, Gemini, Llm, MemoryItem, ProviderId, Role, Store};
use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;
use tempfile::tempdir;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn sse(events: &[Value]) -> String {
    events.iter().map(|e| format!("data: {e}\r\n\r\n")).collect()
}

fn text_event(t: &str) -> Value {
    json!({ "candidates": [{ "content": { "role": "model", "parts": [{ "text": t }] } }] })
}

#[test]
fn sse_parser_handles_chunks_split_anywhere() {
    let raw = "data: {\"a\":1}\r\n\r\ndata: {\"b\":\"héllo\"}\n\n: comment\n\ndata: tail";
    let bytes = raw.as_bytes();
    for split in 1..bytes.len() {
        let mut p = SseParser::default();
        let mut got = p.push(&bytes[..split]);
        got.extend(p.push(&bytes[split..]));
        got.extend(p.finish());
        assert_eq!(got, vec!["{\"a\":1}", "{\"b\":\"héllo\"}", "tail"], "split at {split}");
    }
}

#[test]
fn effort_maps_to_the_right_thinking_setting() {
    assert_eq!(thinking_config("gemini-2.5-flash", Effort::Low), Some(json!({ "thinkingBudget": 1024 })));
    assert_eq!(thinking_config("gemini-2.5-pro", Effort::High), Some(json!({ "thinkingBudget": 24576 })));
    assert_eq!(thinking_config("gemini-3-pro-preview", Effort::Low), Some(json!({ "thinkingLevel": "low" })));
    assert_eq!(thinking_config("gemini-3-pro-preview", Effort::Medium), Some(json!({ "thinkingLevel": "high" })));
    assert_eq!(thinking_config("gemini-2.0-flash", Effort::High), None, "models we know nothing about get no thinking field");
}

fn chat_with(text: &str) -> Chat {
    let d = tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let mut c = s.create_chat("gemini-2.5-flash", Effort::Medium).unwrap();
    c.messages.push(brikai_core::Message { id: "1".into(), role: Role::User, text: text.into(), ts: 1, error: false, steps: vec![] });
    c
}

#[test]
fn request_carries_memory_files_and_skips_error_messages() {
    let mut c = chat_with("first question");
    c.files.push(brikai_core::ContextFile { id: "f".into(), name: "Coin.luau".into(), mime: "text/plain".into(), size: 5, text: Some("print(1)".into()), data_b64: None });
    c.files.push(brikai_core::ContextFile { id: "g".into(), name: "a.png".into(), mime: "image/png".into(), size: 3, text: None, data_b64: Some("AAEC".into()) });
    c.messages.push(brikai_core::Message { id: "2".into(), role: Role::Model, text: "boom".into(), ts: 2, error: true, steps: vec![] });
    c.messages.push(brikai_core::Message { id: "3".into(), role: Role::User, text: "second".into(), ts: 3, error: false, steps: vec![] });
    let mem = vec![MemoryItem { id: "m".into(), text: "I use strict Luau".into(), created: 0 }];

    let body = build_request(&c, &mem);
    let system = body["systemInstruction"]["parts"][0]["text"].as_str().unwrap();
    assert!(system.contains("I use strict Luau"));
    let contents = body["contents"].as_array().unwrap();
    assert_eq!(contents.len(), 2, "error message is not sent back");
    let first = contents[0]["parts"].as_array().unwrap();
    assert!(first[0]["text"].as_str().unwrap().contains("Coin.luau"));
    assert_eq!(first[1]["inlineData"]["mimeType"], "image/png");
    assert_eq!(first[2]["text"], "first question");
    assert_eq!(contents[1]["parts"].as_array().unwrap().len(), 1, "files are attached once, to the first message");
    assert_eq!(body["generationConfig"]["thinkingConfig"]["thinkingBudget"], 8192);
}

#[tokio::test]
async fn list_models_filters_to_chat_models_and_sends_the_key_as_a_header() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1beta/models"))
        .and(header("x-goog-api-key", "KEY123"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "models": [
            { "name": "models/gemini-2.5-flash", "displayName": "Gemini 2.5 Flash", "supportedGenerationMethods": ["generateContent", "countTokens"] },
            { "name": "models/gemini-2.5-pro", "displayName": "Gemini 2.5 Pro", "supportedGenerationMethods": ["generateContent"] },
            { "name": "models/gemini-embedding-001", "displayName": "Embed", "supportedGenerationMethods": ["embedContent"] },
            { "name": "models/gemini-2.5-flash-preview-tts", "displayName": "TTS", "supportedGenerationMethods": ["generateContent"] },
            { "name": "models/imagen-4", "displayName": "Imagen", "supportedGenerationMethods": ["predict"] }
        ]})))
        .mount(&server)
        .await;

    let models = Gemini::with_base(&server.uri()).list_models("KEY123").await.unwrap();
    assert_eq!(models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), vec!["gemini-2.5-pro", "gemini-2.5-flash"]);
    let req = &server.received_requests().await.unwrap()[0];
    assert!(!req.url.as_str().contains("KEY123"), "the key must never appear in a URL");
}

#[tokio::test]
async fn a_bad_key_is_reported_as_an_invalid_key() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({ "error": { "code": 400, "message": "API key not valid. Please pass a valid API key." } })))
        .mount(&server)
        .await;
    let err = Gemini::with_base(&server.uri()).list_models("nope").await.unwrap_err();
    assert!(matches!(err, Error::InvalidKey(ref m) if m.contains("API key not valid")), "{err:?}");
}

#[tokio::test]
async fn quota_errors_are_explained() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429).set_body_json(json!({ "error": { "message": "Quota exceeded" } })))
        .mount(&server)
        .await;
    let err = Gemini::with_base(&server.uri())
        .stream("k", "gemini-2.5-flash", &json!({}), &AtomicBool::new(false), &mut |_| {})
        .await
        .unwrap_err();
    assert!(err.to_string().contains("rate limit or quota"), "{err}");
}

async fn stream_mock(events: Vec<Value>) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-2.5-flash:streamGenerateContent"))
        .and(query_param("alt", "sse"))
        .and(header("x-goog-api-key", "KEY123"))
        .respond_with(ResponseTemplate::new(200).insert_header("content-type", "text/event-stream").set_body_string(sse(&events)))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn streaming_joins_deltas_and_ignores_thought_parts() {
    let server = stream_mock(vec![
        json!({ "candidates": [{ "content": { "parts": [{ "text": "hidden", "thought": true }] } }] }),
        text_event("Hello "),
        text_event("world"),
        json!({ "candidates": [{ "finishReason": "STOP" }] }),
    ])
    .await;
    let mut deltas = vec![];
    let out = Gemini::with_base(&server.uri())
        .stream("KEY123", "gemini-2.5-flash", &json!({}), &AtomicBool::new(false), &mut |d| deltas.push(d.to_string()))
        .await
        .unwrap();
    assert_eq!(out, "Hello world");
    assert_eq!(deltas, vec!["Hello ", "world"]);
}

#[tokio::test]
async fn a_blocked_prompt_is_reported_not_swallowed() {
    let server = stream_mock(vec![json!({ "promptFeedback": { "blockReason": "SAFETY" } })]).await;
    let err = Gemini::with_base(&server.uri())
        .stream("KEY123", "gemini-2.5-flash", &json!({}), &AtomicBool::new(false), &mut |_| {})
        .await
        .unwrap_err();
    assert!(err.to_string().contains("SAFETY"), "{err}");
}

#[tokio::test]
async fn model_ids_cannot_inject_path_segments() {
    let err = Gemini::default().stream("k", "x/../../v1beta/models", &json!({}), &AtomicBool::new(false), &mut |_| {}).await.unwrap_err();
    assert!(matches!(err, Error::Invalid(_)));
}

#[tokio::test]
async fn cancelling_returns_nothing_extra_and_is_not_an_error() {
    let server = stream_mock(vec![text_event("never shown")]).await;
    let out = Gemini::with_base(&server.uri())
        .stream("KEY123", "gemini-2.5-flash", &json!({}), &AtomicBool::new(true), &mut |_| {})
        .await
        .unwrap();
    assert_eq!(out, "");
}

#[tokio::test]
async fn send_message_saves_both_sides_titles_the_chat_and_uses_memory() {
    let server = stream_mock(vec![text_event("Use a debounce "), text_event("flag.")]).await;
    let d = tempdir().unwrap();
    let store = Store::open(d.path()).unwrap();
    store.save_key("KEY123").unwrap();
    store.add_memory("I always use strict Luau").unwrap();
    let chat = store.create_chat("gemini-2.5-flash", Effort::Low).unwrap();

    let mut deltas = String::new();
    let view = engine::send_message(&store, &Llm::new().with_base(ProviderId::Gemini, &server.uri()), &chat.id, "Why does my coin count twice?", &AtomicBool::new(false), &mut |d| deltas.push_str(d))
        .await
        .unwrap();

    assert_eq!(deltas, "Use a debounce flag.");
    assert_eq!(view.title, "Why does my coin count twice?");
    assert_eq!(view.messages.len(), 2);
    assert_eq!(view.messages[1].role, Role::Model);
    assert_eq!(view.messages[1].text, "Use a debounce flag.");
    assert_eq!(store.load_chat(&chat.id).unwrap().messages.len(), 2, "persisted to disk");

    let sent: Value = serde_json::from_slice(&server.received_requests().await.unwrap()[0].body).unwrap();
    assert!(sent["systemInstruction"]["parts"][0]["text"].as_str().unwrap().contains("I always use strict Luau"));
    assert_eq!(sent["generationConfig"]["thinkingConfig"]["thinkingBudget"], 1024);
}

#[tokio::test]
async fn a_failed_request_is_kept_in_the_chat_as_an_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({ "error": { "message": "API key expired." } })))
        .mount(&server)
        .await;
    let d = tempdir().unwrap();
    let store = Store::open(d.path()).unwrap();
    store.save_key("KEY123").unwrap();
    let chat = store.create_chat("gemini-2.5-flash", Effort::Low).unwrap();

    let view = engine::send_message(&store, &Llm::new().with_base(ProviderId::Gemini, &server.uri()), &chat.id, "hi", &AtomicBool::new(false), &mut |_| {}).await.unwrap();
    let last = view.messages.last().unwrap();
    assert!(last.error && last.text.contains("API key expired"));
    assert_eq!(view.messages.len(), 2, "the user's message is never lost");
}

#[tokio::test]
async fn sending_without_a_key_or_text_is_refused() {
    let d = tempdir().unwrap();
    let store = Store::open(d.path()).unwrap();
    let chat = store.create_chat("m", Effort::Low).unwrap();
    let g = Llm::default();
    let flag = AtomicBool::new(false);
    assert!(matches!(engine::send_message(&store, &g, &chat.id, "hi", &flag, &mut |_| {}).await, Err(Error::NoKey)));
    store.save_key("k").unwrap();
    assert!(matches!(engine::send_message(&store, &g, &chat.id, "   ", &flag, &mut |_| {}).await, Err(Error::Invalid(_))));
}
