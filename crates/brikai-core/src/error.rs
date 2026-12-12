use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("No API key is saved on this computer.")]
    NoKey,
    #[error("Google rejected this API key. {0}")]
    InvalidKey(String),
    #[error("{0}")]
    Api(String),
    #[error("Network error: {0}")]
    Network(String),
    #[error("Not found.")]
    NotFound,
    #[error("{0}")]
    Invalid(String),
    #[error("Could not read or write local data: {0}")]
    Io(#[from] std::io::Error),
    #[error("Local data is damaged: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
