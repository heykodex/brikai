//! The real keychain wrapper, run against the `keyring` crate's in-memory test backend.
//! Run with: cargo test -p brikai-core --features os-keychain --test keychain
#![cfg(feature = "os-keychain")]

use brikai_core::secrets::Keychain;
use brikai_core::{Secrets, Store};
use std::sync::Arc;

#[test]
fn the_keychain_wrapper_stores_reads_and_removes_a_secret() {
    keyring::set_default_credential_builder(keyring::mock::default_credential_builder());
    let k = Keychain::new("io.github.heykodex.brikai.test", "gemini-api-key", "Test keychain").unwrap();
    assert_eq!(k.get().unwrap(), None, "nothing stored is not an error");
    k.set("AIzaFakeKey123").unwrap();
    assert_eq!(k.get().unwrap().as_deref(), Some("AIzaFakeKey123"));
    k.delete().unwrap();
    assert_eq!(k.get().unwrap(), None);
    k.delete().unwrap(); // removing nothing is fine
    assert_eq!(k.name(), "Test keychain");
}

#[test]
fn a_store_backed_by_the_keychain_keeps_no_key_file() {
    keyring::set_default_credential_builder(keyring::mock::default_credential_builder());
    let d = tempfile::tempdir().unwrap();
    let k = Keychain::new("io.github.heykodex.brikai.test2", "gemini-api-key", "Test keychain").unwrap();
    let s = Store::open_with(d.path(), Arc::new(k)).unwrap();
    s.save_key("AIzaFakeKey123").unwrap();
    assert!(!d.path().join("api_key").exists());
    assert_eq!(s.load_key().unwrap().as_deref(), Some("AIzaFakeKey123"));
    assert_eq!(s.key_storage().kind, "keychain");
}
