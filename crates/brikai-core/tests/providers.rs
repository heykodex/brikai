//! Claude, OpenAI, DeepSeek, Grok and Groq, tested against mock servers that answer in each provider's real format.

use brikai_core::provider::{conversation_from_chat, function_declarations, json_schema};
use brikai_core::studio::{declarations, Approval, ToolFailure, Tools};
use brikai_core::{engine, studio, Chat, ContextFile, Effort, Error, Llm, MemorySecrets, ProviderId, Store, ALL_PROVIDERS};
use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tempfile::tempdir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn sse(events: &[Value]) -> String {
    events.iter().map(|e| format!("data: {e}\n\n")).collect()
}

fn stream_response(events: &[Value]) -> ResponseTemplate {
    ResponseTemplate::new(200).insert_header("content-type", "text/event-stream").set_body_string(sse(events))
}

async fn bodies(server: &MockServer) -> Vec<Value> {
    server.received_requests().await.unwrap().iter().filter(|r| r.method.as_str() == "POST").map(|r| r.body_json::<Value>().unwrap()).collect()
}

fn chat_with(provider: ProviderId, model: &str, text: &str) -> (tempfile::TempDir, Store, Chat) {
    let d = tempdir().unwrap();
    let store = Store::open(d.path()).unwrap();
    store.save_key_for(provider, "KEY-for-test").unwrap();
    let chat = store.create_chat_with("kodex", provider, model, Effort::Medium, false).unwrap();
    let _ = text;
    (d, store, chat)
}

async fn ask(llm: &Llm, store: &Store, chat: &Chat, text: &str) -> brikai_core::ChatView {
    engine::send_message(store, llm, &chat.id, text, &AtomicBool::new(false), &mut |_| {}).await.unwrap()
}

// ---- the providers themselves -----------------------------------------------------------------------------------------

#[test]
fn every_provider_has_an_id_a_name_and_a_place_to_get_a_key() {
    assert_eq!(ALL_PROVIDERS.len(), 6);
    for p in ALL_PROVIDERS {
        assert_eq!(ProviderId::parse(p.as_str()), Some(p));
        let i = p.info();
        assert!(i.key_url.starts_with("https://") && !i.name.is_empty() && !i.key_hint.is_empty());
        assert_eq!(serde_json::to_value(p).unwrap(), json!(p.as_str()), "the id in files and in the interface is the same word");
    }
    assert_eq!(ProviderId::parse("nope"), None);
}

#[test]
fn tool_declarations_become_lower_case_json_schema() {
    let decls = function_declarations(&Some(declarations()));
    assert_eq!(decls.len(), 6);
    let schema = json_schema(&decls[4]["parameters"]);
    assert_eq!(schema["type"], "object");
    assert_eq!(schema["properties"]["path"]["type"], "string");
    assert_eq!(schema["required"], json!(["path", "source", "base_hash"]));
}

// ---- Claude ----------------------------------------------------------------------------------------------------------

fn claude_text(t: &str) -> Vec<Value> {
    vec![
        json!({ "type": "message_start", "message": { "usage": { "input_tokens": 100, "cache_read_input_tokens": 50, "output_tokens": 1 } } }),
        json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } }),
        json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": t } }),
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn" }, "usage": { "output_tokens": 12 } }),
        json!({ "type": "message_stop" }),
    ]
}

#[tokio::test]
async fn claude_models_are_listed_across_pages_with_the_key_in_a_header() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{ "id": "claude-sonnet-x", "display_name": "Claude Sonnet X", "max_input_tokens": 200000 }],
            "has_more": true, "last_id": "claude-sonnet-x" })))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "id": "claude-haiku-x", "display_name": "Claude Haiku X" }], "has_more": false })))
        .mount(&server)
        .await;
    let llm = Llm::new().with_base(ProviderId::Anthropic, &server.uri());
    let models = llm.list_models(ProviderId::Anthropic, "sk-ant-test").await.unwrap();
    assert_eq!(models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["claude-sonnet-x", "claude-haiku-x"]);
    assert_eq!((models[0].name.as_str(), models[0].input_limit), ("Claude Sonnet X", Some(200000)));
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(reqs[0].headers.get("x-api-key").unwrap(), "sk-ant-test");
    assert_eq!(reqs[0].headers.get("anthropic-version").unwrap(), "2023-06-01");
    assert!(!reqs[0].url.as_str().contains("sk-ant-test"), "the key is never in the URL");
}

#[tokio::test]
async fn claude_answers_stream_and_report_usage_including_cached_input() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/messages")).respond_with(stream_response(&claude_text("Use a debounce flag."))).mount(&server).await;
    let (_d, store, chat) = chat_with(ProviderId::Anthropic, "claude-sonnet-x", "");
    store.add_memory("I always use strict Luau").unwrap();
    store.add_file(&chat.id, "notes.txt", "text/plain", b"coin notes").unwrap();
    let llm = Llm::new().with_base(ProviderId::Anthropic, &server.uri());
    let mut deltas = String::new();
    let view = engine::send_message(&store, &llm, &chat.id, "Why twice?", &AtomicBool::new(false), &mut |d| deltas.push_str(d)).await.unwrap();
    assert_eq!(deltas, "Use a debounce flag.");
    assert_eq!(view.messages.last().unwrap().text, "Use a debounce flag.");
    let u = view.last_usage.unwrap();
    assert_eq!((u.prompt, u.output, u.thoughts), (150, 12, 0), "cached input still fills the context");

    let sent = &bodies(&server).await[0];
    assert_eq!(sent["model"], "claude-sonnet-x");
    assert_eq!(sent["stream"], true);
    assert!(sent["system"].as_str().unwrap().contains("I always use strict Luau"));
    assert!(sent.get("tools").is_none(), "plain chats offer no tools");
    let first = &sent["messages"][0];
    assert_eq!(first["role"], "user");
    let blocks = first["content"].as_array().unwrap();
    assert!(blocks[0]["text"].as_str().unwrap().contains("coin notes"));
    assert_eq!(blocks.last().unwrap()["text"], "Why twice?");
    let report = store.usage_report(brikai_core::store::now_ms(), 7, 0);
    assert_eq!(report.by_model[0].key, "claude-sonnet-x");
}

#[tokio::test]
async fn claude_gets_images_and_pdfs_as_proper_blocks() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(stream_response(&claude_text("ok"))).mount(&server).await;
    let (_d, store, chat) = chat_with(ProviderId::Anthropic, "claude-sonnet-x", "");
    store.add_file(&chat.id, "a.png", "image/png", &[1, 2, 3]).unwrap();
    store.add_file(&chat.id, "b.pdf", "application/pdf", &[4, 5, 6]).unwrap();
    store.add_file(&chat.id, "c.bmp", "image/bmp", &[7, 8]).unwrap();
    ask(&Llm::new().with_base(ProviderId::Anthropic, &server.uri()), &store, &chat, "look").await;
    let blocks = bodies(&server).await[0]["messages"][0]["content"].as_array().unwrap().clone();
    assert!(blocks.iter().any(|b| b["type"] == "image" && b["source"]["media_type"] == "image/png"));
    assert!(blocks.iter().any(|b| b["type"] == "document" && b["source"]["media_type"] == "application/pdf"));
    assert!(blocks.iter().any(|b| b["type"] == "text" && b["text"].as_str().unwrap().contains("c.bmp") && b["text"].as_str().unwrap().contains("not sent")));
}

#[tokio::test]
async fn claude_errors_are_explained_and_kept_in_the_chat() {
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({ "type": "error", "error": { "type": "authentication_error", "message": "invalid x-api-key" } })))
        .mount(&server)
        .await;
    let llm = Llm::new().with_base(ProviderId::Anthropic, &server.uri());
    let err = llm.list_models(ProviderId::Anthropic, "bad").await.unwrap_err();
    assert!(matches!(err, Error::InvalidKey(ref m) if m.contains("Anthropic rejected this API key") && m.contains("invalid x-api-key")), "{err:?}");

    let (_d, store, chat) = chat_with(ProviderId::Anthropic, "claude-sonnet-x", "");
    let view = ask(&llm, &store, &chat, "hi").await;
    let last = view.messages.last().unwrap();
    assert!(last.error && last.text.contains("Anthropic rejected"));
    assert_eq!(view.messages.len(), 2, "the user's message is never lost");
}

// ---- a Studio agent that needs tools ---------------------------------------------------------------------------------

struct Fake {
    calls: Mutex<Vec<(String, Value)>>,
}

impl Tools for Fake {
    fn call<'a>(&'a self, name: &'a str, args: Value, _approval: Option<Approval>) -> BoxFuture<'a, Result<Value, ToolFailure>> {
        Box::pin(async move {
            self.calls.lock().unwrap().push((name.to_string(), args.clone()));
            match name {
                "read_script" => Ok(json!({ "path": args["path"], "className": "Script", "source": "local coins = 0\ncoins += 1", "hash": "h1" })),
                "update_script" => Ok(json!({ "hash": "after" })),
                _ => Ok(json!({ "ok": true })),
            }
        })
    }
}

async fn studio_run(llm: &Llm, store: &Store, chat: &str) -> (brikai_core::ChatView, Vec<String>) {
    let fake = Fake { calls: Mutex::new(vec![]) };
    let view = studio::send_studio_message(store, llm, &fake, chat, "Fix the coin script", &AtomicBool::new(false), &mut |_| {}, &mut |_, _| {}).await.unwrap();
    let names = fake.calls.lock().unwrap().iter().map(|c| c.0.clone()).collect();
    (view, names)
}

fn claude_tool(id: &str, name: &str, args_in_pieces: &[&str]) -> Vec<Value> {
    let mut v = vec![
        json!({ "type": "message_start", "message": { "usage": { "input_tokens": 40, "output_tokens": 1 } } }),
        json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } }),
        json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "Reading it. " } }),
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "content_block_start", "index": 1, "content_block": { "type": "tool_use", "id": id, "name": name, "input": {} } }),
    ];
    for p in args_in_pieces {
        v.push(json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "input_json_delta", "partial_json": p } }));
    }
    v.push(json!({ "type": "content_block_stop", "index": 1 }));
    v.push(json!({ "type": "message_delta", "delta": { "stop_reason": "tool_use" }, "usage": { "output_tokens": 20 } }));
    v
}

#[tokio::test]
async fn claude_can_run_the_studio_agent_through_a_tool_loop() {
    let server = MockServer::start().await;
    for events in [
        claude_tool("toolu_1", "read_script", &["{\"path\": \"ServerScript", "Service/Coins\"}"]),
        claude_tool("toolu_2", "update_script", &["{\"path\":\"ServerScriptService/Coins\",\"source\":\"local coins = 0\\ncoins += 2\",\"base_hash\":\"h1\"}"]),
        claude_text("Done. Ctrl+Z undoes it."),
    ] {
        Mock::given(method("POST")).and(path("/v1/messages")).respond_with(stream_response(&events)).up_to_n_times(1).mount(&server).await;
    }
    let d = tempdir().unwrap();
    let store = Store::open(d.path()).unwrap();
    store.save_key_for(ProviderId::Anthropic, "sk-ant-x").unwrap();
    let chat = store.create_chat_with("kodex", ProviderId::Anthropic, "claude-sonnet-x", Effort::Medium, true).unwrap();
    let llm = Llm::new().with_base(ProviderId::Anthropic, &server.uri());
    let (view, names) = studio_run(&llm, &store, &chat.id).await;
    assert_eq!(names, ["read_script", "read_script", "update_script"], "the agent re-reads to build the diff, then edits");
    let last = view.messages.last().unwrap();
    assert!(!last.error, "{}", last.text);
    assert!(last.text.contains("Ctrl+Z"));
    assert_eq!(last.steps.len(), 2);

    let sent = bodies(&server).await;
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[0]["tools"].as_array().unwrap().len(), 6);
    assert_eq!(sent[0]["tools"][1]["input_schema"]["type"], "object");
    // The second request carries the model's tool_use and our tool_result under the same id.
    let msgs = sent[1]["messages"].as_array().unwrap();
    let assistant = &msgs[msgs.len() - 2];
    assert_eq!(assistant["role"], "assistant");
    let use_block = assistant["content"].as_array().unwrap().iter().find(|b| b["type"] == "tool_use").unwrap();
    assert_eq!((use_block["id"].as_str(), use_block["name"].as_str()), (Some("toolu_1"), Some("read_script")));
    assert_eq!(use_block["input"]["path"], "ServerScriptService/Coins", "arguments sent in pieces are joined");
    let result = &msgs.last().unwrap()["content"][0];
    assert_eq!((result["type"].as_str(), result["tool_use_id"].as_str()), (Some("tool_result"), Some("toolu_1")));
    assert!(result["content"].as_str().unwrap().contains("local coins = 0"));
    let u = view.last_usage.unwrap();
    assert!(u.prompt > 0);
    let spent = store.usage_report(brikai_core::store::now_ms(), 7, 0).total;
    assert_eq!(spent.requests, 1, "one Studio run is one ledger entry");
    assert_eq!(spent.prompt, 40 * 3 + 100 + 50 - 40, "the run's cost is every request added up");
}

// ---- OpenAI, DeepSeek, Grok, Groq ------------------------------------------------------------------------------------

fn oa_text(parts: &[&str], usage: Value) -> Vec<Value> {
    let mut v: Vec<Value> = parts.iter().map(|p| json!({ "choices": [{ "index": 0, "delta": { "content": p } }] })).collect();
    v.push(json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "stop" }] }));
    v.push(json!({ "choices": [], "usage": usage }));
    v.push(json!("[DONE]"));
    v
}

fn oa_stream(events: &[Value]) -> ResponseTemplate {
    let body: String = events.iter().map(|e| if let Some(s) = e.as_str() { format!("data: {s}\n\n") } else { format!("data: {e}\n\n") }).collect();
    ResponseTemplate::new(200).insert_header("content-type", "text/event-stream").set_body_string(body)
}

#[tokio::test]
async fn openai_lists_only_chat_models() {
    let server = MockServer::start().await;
    let ids = ["gpt-4o", "gpt-4o-mini", "o3-mini", "gpt-5", "chatgpt-4o-latest", "whisper-1", "dall-e-3", "text-embedding-3-small", "gpt-4o-audio-preview", "gpt-4o-realtime-preview", "tts-1", "davinci-002", "omni-moderation-latest", "gpt-4o-mini-search-preview", "gpt-image-1", "babbage-002", "gpt-3.5-turbo-instruct"];
    Mock::given(method("GET"))
        .and(path("/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": ids.iter().map(|i| json!({ "id": i })).collect::<Vec<_>>() })))
        .mount(&server)
        .await;
    let llm = Llm::new().with_base(ProviderId::OpenAi, &server.uri());
    let got: Vec<String> = llm.list_models(ProviderId::OpenAi, "sk-test").await.unwrap().into_iter().map(|m| m.id).collect();
    assert_eq!(got, ["chatgpt-4o-latest", "gpt-4o", "gpt-4o-mini", "gpt-5", "o3-mini"]);
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(reqs[0].headers.get("authorization").unwrap(), "Bearer sk-test");
}

#[tokio::test]
async fn groq_models_carry_their_context_window_and_drop_speech_and_guard_models() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [
            { "id": "llama-3.3-70b-versatile", "context_window": 131072, "active": true },
            { "id": "openai/gpt-oss-120b", "context_window": 131072 },
            { "id": "whisper-large-v3", "context_window": 448 },
            { "id": "meta-llama/llama-guard-4-12b", "context_window": 131072 },
            { "id": "playai-tts", "context_window": 8192 },
            { "id": "old-model", "context_window": 8192, "active": false } ] })))
        .mount(&server)
        .await;
    let llm = Llm::new().with_base(ProviderId::Groq, &server.uri());
    let models = llm.list_models(ProviderId::Groq, "gsk_x").await.unwrap();
    assert_eq!(models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["llama-3.3-70b-versatile", "openai/gpt-oss-120b"]);
    assert_eq!(models[0].input_limit, Some(131072));
}

#[tokio::test]
async fn openai_style_answers_stream_and_split_reasoning_tokens_out_of_the_output() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(oa_stream(&oa_text(&["Hello ", "there."], json!({ "prompt_tokens": 90, "completion_tokens": 50, "completion_tokens_details": { "reasoning_tokens": 30 } }))))
        .mount(&server)
        .await;
    let (_d, store, chat) = chat_with(ProviderId::OpenAi, "o3-mini", "");
    let llm = Llm::new().with_base(ProviderId::OpenAi, &server.uri());
    let mut deltas: Vec<String> = vec![];
    let view = engine::send_message(&store, &llm, &chat.id, "hi", &AtomicBool::new(false), &mut |d| deltas.push(d.to_string())).await.unwrap();
    assert_eq!(deltas, ["Hello ", "there."]);
    let u = view.last_usage.unwrap();
    assert_eq!((u.prompt, u.output, u.thoughts), (90, 20, 30));
    let sent = &bodies(&server).await[0];
    assert_eq!(sent["stream_options"]["include_usage"], true);
    assert_eq!(sent["reasoning_effort"], "medium");
    assert_eq!(sent["messages"][0]["role"], "system");
    assert_eq!(sent["messages"][1], json!({ "role": "user", "content": "hi" }));
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(reqs[0].headers.get("authorization").unwrap(), "Bearer KEY-for-test");
}

#[tokio::test]
async fn reasoning_effort_is_only_sent_to_models_that_accept_it() {
    let cases = [
        (ProviderId::OpenAi, "gpt-4o", false),
        (ProviderId::OpenAi, "gpt-5-mini", true),
        (ProviderId::OpenAi, "o4-mini", true),
        (ProviderId::Grok, "grok-4", false),
        (ProviderId::Grok, "grok-3-mini", true),
        (ProviderId::Groq, "llama-3.3-70b-versatile", false),
        (ProviderId::Groq, "openai/gpt-oss-20b", true),
        (ProviderId::DeepSeek, "deepseek-reasoner", false),
    ];
    for (p, model, sent) in cases {
        let server = MockServer::start().await;
        Mock::given(method("POST")).respond_with(oa_stream(&oa_text(&["ok"], json!({ "prompt_tokens": 1, "completion_tokens": 1 })))).mount(&server).await;
        let (_d, store, chat) = chat_with(p, model, "");
        store.set_chat_provider_options(&chat.id, p, model, Effort::High).unwrap();
        ask(&Llm::new().with_base(p, &server.uri()), &store, &chat, "hi").await;
        let body = &bodies(&server).await[0];
        assert_eq!(body.get("reasoning_effort").is_some(), sent, "{p:?} {model}");
        if sent {
            assert_eq!(body["reasoning_effort"], "high");
        }
    }
}

#[tokio::test]
async fn groq_usage_is_read_from_its_own_field_too() {
    let server = MockServer::start().await;
    let events = vec![
        json!({ "choices": [{ "delta": { "content": "hi" } }] }),
        json!({ "choices": [{ "delta": {}, "finish_reason": "stop" }], "x_groq": { "usage": { "prompt_tokens": 7, "completion_tokens": 3 } } }),
    ];
    Mock::given(method("POST")).respond_with(oa_stream(&events)).mount(&server).await;
    let (_d, store, chat) = chat_with(ProviderId::Groq, "llama-3.3-70b-versatile", "");
    let view = ask(&Llm::new().with_base(ProviderId::Groq, &server.uri()), &store, &chat, "hi").await;
    let u = view.last_usage.unwrap();
    assert_eq!((u.prompt, u.output), (7, 3));
}

#[tokio::test]
async fn account_and_quota_errors_are_explained_per_company() {
    for (status, who, phrase) in [(402, ProviderId::DeepSeek, "no credit left"), (429, ProviderId::Grok, "rate limit or quota"), (401, ProviderId::OpenAi, "OpenAI rejected this API key")] {
        let server = MockServer::start().await;
        Mock::given(method("POST")).respond_with(ResponseTemplate::new(status).set_body_json(json!({ "error": { "message": "Details here" } }))).mount(&server).await;
        let (_d, store, chat) = chat_with(who, "m", "");
        let view = ask(&Llm::new().with_base(who, &server.uri()), &store, &chat, "hi").await;
        let last = view.messages.last().unwrap();
        assert!(last.error && last.text.contains(phrase) && last.text.contains(who.company()) && last.text.contains("Details here"), "{}", last.text);
    }
}

fn oa_tool(id: &str, name: &str, pieces: &[&str]) -> Vec<Value> {
    let mut v = vec![json!({ "choices": [{ "delta": { "content": "On it. " } }] })];
    v.push(json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "id": id, "type": "function", "function": { "name": name, "arguments": "" } }] } }] }));
    for p in pieces {
        v.push(json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "function": { "arguments": p } }] } }] }));
    }
    v.push(json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }] }));
    v.push(json!({ "choices": [], "usage": { "prompt_tokens": 40, "completion_tokens": 10 } }));
    v
}

#[tokio::test]
async fn openai_style_providers_can_run_the_studio_agent_through_a_tool_loop() {
    for p in [ProviderId::OpenAi, ProviderId::DeepSeek, ProviderId::Grok, ProviderId::Groq] {
        let server = MockServer::start().await;
        for events in [
            oa_tool("call_a", "read_script", &["{\"pa", "th\": \"ServerScriptService/Coins\"}"]),
            oa_tool("call_b", "update_script", &["{\"path\":\"ServerScriptService/Coins\",\"source\":\"local coins = 0\\ncoins += 2\",\"base_hash\":\"h1\"}"]),
            oa_text(&["All done."], json!({ "prompt_tokens": 60, "completion_tokens": 5 })),
        ] {
            Mock::given(method("POST")).and(path("/chat/completions")).respond_with(oa_stream(&events)).up_to_n_times(1).mount(&server).await;
        }
        let d = tempdir().unwrap();
        let store = Store::open(d.path()).unwrap();
        store.save_key_for(p, "key-1").unwrap();
        let chat = store.create_chat_with("kodex", p, "some-model", Effort::Low, true).unwrap();
        let (view, names) = studio_run(&Llm::new().with_base(p, &server.uri()), &store, &chat.id).await;
        assert_eq!(names, ["read_script", "read_script", "update_script"], "{p:?}");
        let last = view.messages.last().unwrap();
        assert!(!last.error && last.text.contains("All done."), "{p:?}: {}", last.text);

        let sent = bodies(&server).await;
        assert_eq!(sent[0]["tools"][1]["function"]["name"], "read_script");
        assert_eq!(sent[0]["tools"][1]["function"]["parameters"]["properties"]["path"]["type"], "string");
        let msgs = sent[1]["messages"].as_array().unwrap();
        let assistant = &msgs[msgs.len() - 2];
        assert_eq!(assistant["role"], "assistant");
        let call = &assistant["tool_calls"][0];
        assert_eq!(call["id"], "call_a");
        let args: Value = serde_json::from_str(call["function"]["arguments"].as_str().unwrap()).unwrap();
        assert_eq!(args["path"], "ServerScriptService/Coins", "arguments sent in pieces are joined");
        let tool = msgs.last().unwrap();
        assert_eq!((tool["role"].as_str(), tool["tool_call_id"].as_str()), (Some("tool"), Some("call_a")));
        assert!(tool["content"].as_str().unwrap().contains("local coins = 0"));
    }
}

#[tokio::test]
async fn deepseek_reasoning_is_handed_back_with_the_tool_results() {
    let server = MockServer::start().await;
    let first = vec![
        json!({ "choices": [{ "delta": { "reasoning_content": "I should " } }] }),
        json!({ "choices": [{ "delta": { "reasoning_content": "read it." } }] }),
        json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "id": "c1", "function": { "name": "read_script", "arguments": "{\"path\":\"A\"}" } }] } }] }),
        json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }] }),
    ];
    for events in [first, oa_text(&["Fine."], json!({ "prompt_tokens": 5, "completion_tokens": 2 }))] {
        Mock::given(method("POST")).respond_with(oa_stream(&events)).up_to_n_times(1).mount(&server).await;
    }
    let d = tempdir().unwrap();
    let store = Store::open(d.path()).unwrap();
    store.save_key_for(ProviderId::DeepSeek, "sk-d").unwrap();
    let chat = store.create_chat_with("kodex", ProviderId::DeepSeek, "deepseek-reasoner", Effort::Low, true).unwrap();
    studio_run(&Llm::new().with_base(ProviderId::DeepSeek, &server.uri()), &store, &chat.id).await;
    let sent = bodies(&server).await;
    let msgs = sent[1]["messages"].as_array().unwrap();
    assert_eq!(msgs[msgs.len() - 2]["reasoning_content"], "I should read it.");
    assert!(sent[0]["messages"].as_array().unwrap().iter().all(|m| m.get("reasoning_content").is_none()));
}

#[tokio::test]
async fn a_tool_call_cut_off_by_the_output_limit_is_reported_not_run() {
    let server = MockServer::start().await;
    let events = vec![
        json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "id": "c", "function": { "name": "update_script", "arguments": "{\"path\":\"A\",\"sour" } }] } }] }),
        json!({ "choices": [{ "delta": {}, "finish_reason": "length" }] }),
    ];
    Mock::given(method("POST")).respond_with(oa_stream(&events)).mount(&server).await;
    let d = tempdir().unwrap();
    let store = Store::open(d.path()).unwrap();
    store.save_key_for(ProviderId::OpenAi, "k").unwrap();
    let chat = store.create_chat_with("kodex", ProviderId::OpenAi, "gpt-4o", Effort::Low, true).unwrap();
    let (view, names) = studio_run(&Llm::new().with_base(ProviderId::OpenAi, &server.uri()), &store, &chat.id).await;
    assert!(names.is_empty(), "a half-written change never reaches Studio");
    let last = view.messages.last().unwrap();
    assert!(last.error && last.text.contains("ran out of room"));
}

#[tokio::test]
async fn images_go_to_providers_that_read_them_and_are_noted_for_those_that_cannot() {
    for (p, model, image_sent) in [(ProviderId::OpenAi, "gpt-4o", true), (ProviderId::Grok, "grok-4", true), (ProviderId::DeepSeek, "deepseek-chat", false)] {
        let server = MockServer::start().await;
        Mock::given(method("POST")).respond_with(oa_stream(&oa_text(&["ok"], json!({ "prompt_tokens": 1, "completion_tokens": 1 })))).mount(&server).await;
        let (_d, store, chat) = chat_with(p, model, "");
        store.add_file(&chat.id, "shot.png", "image/png", &[1, 2, 3]).unwrap();
        store.add_file(&chat.id, "doc.pdf", "application/pdf", &[4, 5]).unwrap();
        ask(&Llm::new().with_base(p, &server.uri()), &store, &chat, "look").await;
        let content = bodies(&server).await[0]["messages"][1]["content"].clone();
        let text = content.to_string();
        assert_eq!(text.contains("image_url"), image_sent, "{p:?}");
        assert_eq!(text.contains("\"type\":\"file\""), p == ProviderId::OpenAi, "{p:?}: only OpenAI takes PDFs");
        if !image_sent {
            assert!(content.is_string() && text.contains("shot.png") && text.contains("not sent"), "{text}");
        }
    }
}

// ---- keys and chats --------------------------------------------------------------------------------------------------

#[test]
fn each_provider_has_its_own_key_and_resetting_one_leaves_the_others() {
    let d = tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    assert!(s.providers_with_keys().is_empty());
    s.save_key_for(ProviderId::Anthropic, "sk-ant-aaa").unwrap();
    s.save_key_for(ProviderId::Groq, "gsk_bbb").unwrap();
    s.save_key("AIzaCCC").unwrap();
    assert_eq!(s.providers_with_keys(), [ProviderId::Gemini, ProviderId::Anthropic, ProviderId::Groq]);
    assert_eq!(s.load_key_for(ProviderId::Anthropic).unwrap().as_deref(), Some("sk-ant-aaa"));
    assert_eq!(s.load_key_for(ProviderId::OpenAi).unwrap(), None);
    assert!(d.path().join("api_key").is_file(), "Gemini keeps the file name older versions used");
    assert!(d.path().join("api_key.anthropic").is_file());

    s.reset_key_for(ProviderId::Anthropic).unwrap();
    assert_eq!(s.providers_with_keys(), [ProviderId::Gemini, ProviderId::Groq]);
    assert!(!d.path().join("api_key.anthropic").exists());
    s.reset_all_keys().unwrap();
    assert!(s.providers_with_keys().is_empty());
    s.reset_all_keys().unwrap();
}

#[test]
fn keys_go_to_the_secure_store_provider_by_provider() {
    let d = tempdir().unwrap();
    let claude = Arc::new(MemorySecrets::new());
    let openai = Arc::new(MemorySecrets::new());
    let s = Store::open(d.path()).unwrap().with_secrets(ProviderId::Anthropic, claude.clone()).with_secrets(ProviderId::OpenAi, openai.clone());
    s.save_key_for(ProviderId::Anthropic, "sk-ant-1").unwrap();
    s.save_key_for(ProviderId::OpenAi, "sk-2").unwrap();
    s.save_key_for(ProviderId::Groq, "gsk_3").unwrap();
    assert_eq!((claude.peek().as_deref(), openai.peek().as_deref()), (Some("sk-ant-1"), Some("sk-2")), "no key lands in another provider's entry");
    assert_eq!(s.key_storage_for(ProviderId::Anthropic).kind, "keychain");
    assert_eq!(s.key_storage_for(ProviderId::Groq).kind, "file", "a provider with no secure store falls back to a private file");
    assert!(!d.path().join("api_key.anthropic").exists() && !d.path().join("api_key.openai").exists());
    s.reset_key_for(ProviderId::OpenAi).unwrap();
    assert_eq!(openai.peek(), None);
    assert_eq!(claude.peek().as_deref(), Some("sk-ant-1"));
}

#[test]
fn a_chat_saved_before_providers_existed_is_a_gemini_chat() {
    let d = tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let c = s.create_chat("gemini-2.5-flash", Effort::Low).unwrap();
    let path = d.path().join("chats").join(format!("{}.json", c.id));
    let mut v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("provider");
    std::fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
    assert_eq!(s.load_chat(&c.id).unwrap().provider, ProviderId::Gemini);
    assert_eq!(s.load_settings().provider, ProviderId::Gemini);
}

#[test]
fn the_last_provider_chosen_is_what_new_chats_start_with() {
    let d = tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let c = s.create_chat("gemini-2.5-flash", Effort::Low).unwrap();
    s.set_chat_provider_options(&c.id, ProviderId::Grok, "grok-4", Effort::High).unwrap();
    let next = s.create_chat("anything", Effort::Low).unwrap();
    assert_eq!(next.provider, ProviderId::Grok);
    assert_eq!(s.load_settings().model.as_deref(), Some("grok-4"));
    // set_chat_options keeps the chat's own provider.
    let kept = s.set_chat_options(&next.id, "grok-3-mini", Effort::Low).unwrap();
    assert_eq!(kept.provider, ProviderId::Grok);
}

#[tokio::test]
async fn a_chat_uses_its_own_providers_key_and_stops_if_that_one_is_missing() {
    let d = tempdir().unwrap();
    let store = Store::open(d.path()).unwrap();
    store.save_key("AIza-only-gemini").unwrap();
    let chat = store.create_chat_with("kodex", ProviderId::Anthropic, "claude-sonnet-x", Effort::Low, false).unwrap();
    let llm = Llm::default();
    let err = engine::send_message(&store, &llm, &chat.id, "hi", &AtomicBool::new(false), &mut |_| {}).await.unwrap_err();
    assert!(matches!(err, Error::NoKey), "a Gemini key is never sent to Anthropic");
}

#[tokio::test]
async fn the_provider_can_change_in_the_middle_of_a_chat_and_history_comes_along() {
    let claude = MockServer::start().await;
    let openai = MockServer::start().await;
    Mock::given(method("POST")).respond_with(stream_response(&claude_text("Claude says hi."))).mount(&claude).await;
    Mock::given(method("POST")).respond_with(oa_stream(&oa_text(&["GPT says hi."], json!({ "prompt_tokens": 1, "completion_tokens": 1 })))).mount(&openai).await;
    let d = tempdir().unwrap();
    let store = Store::open(d.path()).unwrap();
    store.save_key_for(ProviderId::Anthropic, "sk-ant-1").unwrap();
    store.save_key_for(ProviderId::OpenAi, "sk-1").unwrap();
    let chat = store.create_chat_with("kodex", ProviderId::Anthropic, "claude-sonnet-x", Effort::Low, false).unwrap();
    let llm = Llm::new().with_base(ProviderId::Anthropic, &claude.uri()).with_base(ProviderId::OpenAi, &openai.uri());
    ask(&llm, &store, &chat, "first question").await;
    store.set_chat_provider_options(&chat.id, ProviderId::OpenAi, "gpt-4o", Effort::Low).unwrap();
    let view = ask(&llm, &store, &chat, "second question").await;
    assert_eq!(view.provider, ProviderId::OpenAi);
    assert_eq!(view.messages.last().unwrap().text, "GPT says hi.");
    let sent = &bodies(&openai).await[0];
    let roles: Vec<&str> = sent["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
    assert_eq!(roles, ["system", "user", "assistant", "user"]);
    assert_eq!(sent["messages"][2]["content"], "Claude says hi.");
    let report = store.usage_report(brikai_core::store::now_ms(), 7, 0);
    assert_eq!(report.total.requests, 2);
}

#[test]
fn conversations_skip_failed_requests_and_attach_files_to_the_first_message_only() {
    let d = tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let mut c = s.create_chat("m", Effort::Low).unwrap();
    c.files.push(ContextFile { id: "f".into(), name: "a.lua".into(), mime: "text/plain".into(), size: 3, text: Some("x=1".into()), data_b64: None });
    let msg = |role, text: &str, error| brikai_core::Message { id: "i".into(), role, text: text.into(), ts: 0, error, steps: vec![] };
    c.messages = vec![msg(brikai_core::Role::User, "one", false), msg(brikai_core::Role::Model, "failed", true), msg(brikai_core::Role::User, "two", false)];
    let conv = conversation_from_chat(&c, "sys");
    assert_eq!(conv.messages.len(), 2);
    assert_eq!(conv.messages[0].parts.len(), 2, "file then text");
    assert_eq!(conv.messages[1].parts.len(), 1);
}
