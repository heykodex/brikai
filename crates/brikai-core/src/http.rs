//! Pieces every provider client shares.

use crate::error::Error;
use crate::provider::ProviderId;
use serde_json::Value;
use std::time::Duration;

pub(crate) fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(120))
        .build()
        .expect("HTTP client")
}

pub(crate) fn net(e: reqwest::Error) -> Error {
    Error::Network(e.without_url().to_string())
}

/// Turns an error response into something the person can act on. Every provider here puts its message at
/// `error.message` (or `error` as a plain string), so one function covers them.
pub(crate) fn api_error(provider: ProviderId, status: u16, body: &str) -> Error {
    let v = serde_json::from_str::<Value>(body).ok();
    let message = v
        .as_ref()
        .and_then(|v| v["error"]["message"].as_str().or_else(|| v["error"].as_str()).map(str::to_string))
        .unwrap_or_else(|| body.chars().take(200).collect());
    let who = provider.company();
    match status {
        401 | 403 => Error::InvalidKey(format!("{who} rejected this API key. {message}")),
        402 => Error::Api(format!("{who} says this account has no credit left. {message}")),
        429 => Error::Api(format!("{who} says you've hit a rate limit or quota. {message}")),
        _ => Error::Api(format!("{who} returned an error ({status}). {message}")),
    }
}

pub(crate) fn check_model(model: &str) -> crate::error::Result<()> {
    if model.is_empty() || model.len() > 200 || model.chars().any(|c| c.is_control()) {
        return Err(Error::Invalid("Pick a model first.".into()));
    }
    Ok(())
}
