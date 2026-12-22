//! Bots: named helpers that each have their own memory and speciality. Everyone starts with Kodex.

use crate::error::{Error, Result};
use crate::store::{now_ms, valid_id, Store};
use crate::types::*;
use std::fs;

const MAX_BOTS: usize = 20;
const MAX_NAME: usize = 30;
const MAX_SPECIALITY: usize = 1500;
/// A bot's picture is a small data URL. The interface shrinks pictures to 128 pixels before sending them.
const MAX_IMAGE_CHARS: usize = 250_000;

fn kodex() -> Bot {
    Bot { id: KODEX_ID.into(), name: "Kodex".into(), image: None, speciality: String::new(), created: 0, builtin: true }
}

fn clean_image(image: Option<String>) -> Result<Option<String>> {
    let Some(img) = image.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else { return Ok(None) };
    let ok_type = ["data:image/png;base64,", "data:image/jpeg;base64,", "data:image/webp;base64,"].iter().any(|p| img.starts_with(p));
    if !ok_type {
        return Err(Error::Invalid("Use a PNG, JPEG or WebP picture.".into()));
    }
    if img.len() > MAX_IMAGE_CHARS {
        return Err(Error::Invalid("That picture is too large. Pick a smaller one.".into()));
    }
    let b64 = img.split_once(',').map(|x| x.1).unwrap_or("");
    if !b64.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=') {
        return Err(Error::Invalid("That picture couldn't be read.".into()));
    }
    Ok(Some(img))
}

fn clean_name(name: &str) -> Result<String> {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(Error::Invalid("Give the bot a name.".into()));
    }
    if name.chars().count() > MAX_NAME {
        return Err(Error::Invalid(format!("A bot's name can be up to {MAX_NAME} characters.")));
    }
    Ok(name)
}

fn clean_speciality(s: &str) -> Result<String> {
    let s = s.trim();
    if s.chars().count() > MAX_SPECIALITY {
        return Err(Error::Invalid(format!("A speciality can be up to {MAX_SPECIALITY} characters.")));
    }
    Ok(s.to_string())
}

impl Store {
    fn bots_path(&self) -> std::path::PathBuf {
        self.root.join("bots.json")
    }

    fn saved_bots(&self) -> Vec<Bot> {
        fs::read(self.bots_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn save_bots(&self, bots: &[Bot]) -> Result<()> {
        Self::write_atomic(&self.bots_path(), &serde_json::to_vec_pretty(bots)?, false)
    }

    /// Kodex first, then the bots the person made, oldest first.
    pub fn list_bots(&self) -> Vec<Bot> {
        let saved = self.saved_bots();
        let mut out = vec![kodex()];
        if let Some(k) = saved.iter().find(|b| b.id == KODEX_ID) {
            out[0].image = k.image.clone();
        }
        let mut rest: Vec<Bot> = saved.into_iter().filter(|b| b.id != KODEX_ID && valid_id(&b.id)).map(|mut b| { b.builtin = false; b }).collect();
        rest.sort_by_key(|b| b.created);
        out.extend(rest);
        out
    }

    /// A bot by id. A bot that no longer exists falls back to Kodex so an old chat keeps working.
    pub fn get_bot(&self, id: &str) -> Bot {
        self.list_bots().into_iter().find(|b| b.id == id).unwrap_or_else(kodex)
    }

    pub fn create_bot(&self, name: &str, speciality: &str, image: Option<String>) -> Result<Bot> {
        let name = clean_name(name)?;
        let speciality = clean_speciality(speciality)?;
        let image = clean_image(image)?;
        let mut saved = self.saved_bots();
        let all = self.list_bots();
        if all.len() >= MAX_BOTS {
            return Err(Error::Invalid(format!("You can have up to {MAX_BOTS} bots. Delete one first.")));
        }
        if all.iter().any(|b| b.name.to_lowercase() == name.to_lowercase()) {
            return Err(Error::Invalid("You already have a bot with that name.".into()));
        }
        let bot = Bot { id: uuid::Uuid::new_v4().to_string(), name, image, speciality, created: now_ms(), builtin: false };
        saved.push(bot.clone());
        self.save_bots(&saved)?;
        Ok(bot)
    }

    /// Changes a bot. Kodex keeps its name and does everything, so only its picture can change.
    pub fn update_bot(&self, id: &str, name: &str, speciality: &str, image: Option<String>) -> Result<Bot> {
        let image = clean_image(image)?;
        let mut saved = self.saved_bots();
        if id == KODEX_ID {
            match saved.iter_mut().find(|b| b.id == KODEX_ID) {
                Some(k) => k.image = image,
                None => saved.push(Bot { image, ..kodex() }),
            }
            self.save_bots(&saved)?;
            return Ok(self.get_bot(KODEX_ID));
        }
        let name = clean_name(name)?;
        let speciality = clean_speciality(speciality)?;
        if self.list_bots().iter().any(|b| b.id != id && b.name.to_lowercase() == name.to_lowercase()) {
            return Err(Error::Invalid("You already have a bot with that name.".into()));
        }
        let bot = saved.iter_mut().find(|b| b.id == id).ok_or(Error::NotFound)?;
        bot.name = name;
        bot.speciality = speciality;
        bot.image = image;
        let out = bot.clone();
        self.save_bots(&saved)?;
        Ok(out)
    }

    /// Deletes a bot and its memory. Its chats are kept and move to Kodex.
    pub fn delete_bot(&self, id: &str) -> Result<()> {
        if id == KODEX_ID {
            return Err(Error::Invalid("Kodex is the bot everyone has, so it can't be deleted.".into()));
        }
        let mut saved = self.saved_bots();
        if !saved.iter().any(|b| b.id == id) {
            return Err(Error::NotFound);
        }
        for mut chat in self.all_chats().into_iter().filter(|c| c.bot_id == id) {
            chat.bot_id = KODEX_ID.to_string();
            self.save_chat(&chat)?;
        }
        saved.retain(|b| b.id != id);
        self.save_bots(&saved)?;
        if let Ok(p) = self.memory_path(id) {
            let _ = fs::remove_file(p);
        }
        Ok(())
    }
}
