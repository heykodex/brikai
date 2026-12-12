use crate::error::{Error, Result};

pub const MAX_FILE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_CHAT_FILE_BYTES: u64 = 12 * 1024 * 1024;

const TEXT_EXTENSIONS: &[&str] = &[
    "lua", "luau", "txt", "md", "json", "toml", "yaml", "yml", "csv", "xml", "html", "css", "js", "ts", "tsx", "jsx", "py", "rs", "cfg",
    "ini", "log", "rbxmx", "rbxlx",
];

pub enum Content {
    Text(String),
    Binary,
}

/// Keeps only the final path component so a file name can never point somewhere else.
pub fn clean_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("").trim();
    let base: String = base.chars().filter(|c| !c.is_control()).take(120).collect();
    if base.is_empty() { "file".to_string() } else { base }
}

fn extension(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// Decides how a file is stored and sent to the model. Unsupported types are rejected with a reason the user can act on.
pub fn classify(name: &str, mime: &str, bytes: &[u8]) -> Result<(String, Content)> {
    if bytes.is_empty() {
        return Err(Error::Invalid(format!("{name} is empty.")));
    }
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid(format!("{name} is larger than {} MB.", MAX_FILE_BYTES / 1024 / 1024)));
    }
    let ext = extension(name);
    let mime = mime.trim().to_ascii_lowercase();
    let is_binary_mime = mime == "application/pdf" || mime.starts_with("image/");
    if is_binary_mime {
        return Ok((mime, Content::Binary));
    }
    if mime.starts_with("text/") || TEXT_EXTENSIONS.contains(&ext.as_str()) || mime == "application/json" {
        let text = String::from_utf8(bytes.to_vec()).map_err(|_| Error::Invalid(format!("{name} is not valid UTF-8 text.")))?;
        return Ok(("text/plain".to_string(), Content::Text(text)));
    }
    Err(Error::Invalid(format!(
        "{name} can't be added. Brik AI accepts text and code files, images and PDFs."
    )))
}
