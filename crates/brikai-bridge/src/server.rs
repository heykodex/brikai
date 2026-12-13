use crate::{Bridge, Decision, StudioInfo, PROTOCOL};
use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

type Reply = (StatusCode, Json<Value>);

fn err(code: StatusCode, message: &str) -> Reply {
    (code, Json(json!({ "error": message })))
}

/// Only the local app is meant to be called from the local plugin. Rejecting browser requests and unexpected Host
/// headers stops a web page from talking to this server (including through DNS rebinding).
async fn guard(State(hosts): State<Arc<Vec<String>>>, req: Request, next: Next) -> Response {
    let host_ok = req.headers().get(header::HOST).and_then(|h| h.to_str().ok()).is_some_and(|h| hosts.iter().any(|a| a == h));
    if !host_ok || req.headers().contains_key(header::ORIGIN) {
        return err(StatusCode::FORBIDDEN, "Not allowed.").into_response();
    }
    next.run(req).await
}

fn bearer(h: &HeaderMap) -> Option<&str> {
    h.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ")
}

fn authed(b: &Bridge, h: &HeaderMap) -> Result<String, Reply> {
    match bearer(h) {
        Some(t) if b.touch(t) => Ok(t.to_string()),
        _ => Err(err(StatusCode::UNAUTHORIZED, "This connection is no longer valid.")),
    }
}

pub fn router(bridge: Bridge, port: u16) -> Router {
    let hosts = Arc::new(vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")]);
    Router::new()
        .route("/v1/hello", get(hello))
        .route("/v1/pair", post(pair))
        .route("/v1/pair/{id}", get(pair_status))
        .route("/v1/status", get(status))
        .route("/v1/ping", get(ping))
        .route("/v1/permission/{id}", post(permission))
        .route("/v1/commands", get(commands))
        .route("/v1/results/{id}", post(result))
        .route("/v1/disconnect", post(disconnect))
        .layer(middleware::from_fn_with_state(hosts, guard))
        .with_state(bridge)
}

async fn hello(State(b): State<Bridge>) -> Json<Value> {
    Json(json!({ "app": "brikai", "appKind": "desktop", "version": b.app_version(), "protocol": PROTOCOL }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PairBody {
    plugin_version: String,
    studio: StudioInfo,
}

async fn pair(State(b): State<Bridge>, Json(body): Json<PairBody>) -> Reply {
    match b.begin_pairing(body.studio, &body.plugin_version) {
        Ok((id, code)) => (StatusCode::OK, Json(json!({ "pairingId": id, "code": code, "ttlSeconds": crate::PAIRING_TTL_MS / 1000 }))),
        Err(_) => err(StatusCode::TOO_MANY_REQUESTS, "Wait a moment before asking again."),
    }
}

async fn pair_status(State(b): State<Bridge>, Path(id): Path<String>) -> Json<Value> {
    match b.pairing_status(&id) {
        ("approved", Some((token, session_id))) => Json(json!({ "status": "approved", "token": token, "sessionId": session_id })),
        (status, _) => Json(json!({ "status": status })),
    }
}

#[derive(Deserialize)]
struct StatusQuery {
    since: Option<u64>,
    wait: Option<u64>,
}

/// Returns the current status. With `since` and `wait`, holds the request open until something changes.
async fn status(State(b): State<Bridge>, headers: HeaderMap, Query(q): Query<StatusQuery>) -> Reply {
    if let Err(e) = authed(&b, &headers) {
        return e;
    }
    let mut rx = b.subscribe();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(q.wait.unwrap_or(0).min(25));
    if let Some(since) = q.since {
        loop {
            if b.rev() > since {
                break;
            }
            if tokio::time::timeout_at(deadline, rx.changed()).await.is_err() {
                break;
            }
        }
    }
    // Still valid after waiting? A disconnect or a new pairing while we waited ends this session.
    match bearer(&headers) {
        Some(t) if b.touch(t) => (StatusCode::OK, Json(b.plugin_status())),
        _ => err(StatusCode::UNAUTHORIZED, "This connection is no longer valid."),
    }
}

async fn ping(State(b): State<Bridge>, headers: HeaderMap) -> Reply {
    match authed(&b, &headers) {
        Ok(_) => (StatusCode::OK, Json(json!({ "ok": true, "serverMs": b.snapshot().now_ms }))),
        Err(e) => e,
    }
}

#[derive(Deserialize)]
struct DecisionBody {
    decision: String,
}

async fn permission(State(b): State<Bridge>, headers: HeaderMap, Path(id): Path<String>, Json(body): Json<DecisionBody>) -> Reply {
    if let Err(e) = authed(&b, &headers) {
        return e;
    }
    let decision = match body.decision.as_str() {
        "allow" => Decision::Allow,
        "deny" => Decision::Deny,
        _ => return err(StatusCode::BAD_REQUEST, "decision must be allow or deny."),
    };
    if b.resolve_permission(&id, decision) {
        (StatusCode::OK, Json(json!({ "ok": true })))
    } else {
        err(StatusCode::CONFLICT, "That request was already answered.")
    }
}

async fn disconnect(State(b): State<Bridge>, headers: HeaderMap) -> Reply {
    match bearer(&headers) {
        Some(t) if b.disconnect_token(t) => (StatusCode::OK, Json(json!({ "ok": true }))),
        _ => err(StatusCode::UNAUTHORIZED, "This connection is no longer valid."),
    }
}

#[derive(Deserialize)]
struct CommandQuery {
    wait: Option<u64>,
}

/// The plugin holds this request open and receives the next job as soon as the app has one.
async fn commands(State(b): State<Bridge>, headers: HeaderMap, Query(q): Query<CommandQuery>) -> Reply {
    let token = match authed(&b, &headers) {
        Ok(t) => t,
        Err(e) => return e,
    };
    let cmd = b.next_command(&token, Duration::from_secs(q.wait.unwrap_or(0).min(25))).await;
    match bearer(&headers) {
        Some(t) if b.touch(t) => (StatusCode::OK, Json(json!({ "command": cmd }))),
        _ => err(StatusCode::UNAUTHORIZED, "This connection is no longer valid."),
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ResultBody {
    ok: bool,
    value: Value,
    error: Option<String>,
}

async fn result(State(b): State<Bridge>, headers: HeaderMap, Path(id): Path<String>, Json(body): Json<ResultBody>) -> Reply {
    if let Err(e) = authed(&b, &headers) {
        return e;
    }
    if b.finish_command(&id, body.ok, body.value, body.error) {
        (StatusCode::OK, Json(json!({ "ok": true })))
    } else {
        err(StatusCode::NOT_FOUND, "Nobody is waiting for that result.")
    }
}
