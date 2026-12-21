use brikai_core::{Error, MemorySecrets, Secrets, Store};
use std::sync::Arc;
use tempfile::tempdir;

fn rig() -> (tempfile::TempDir, Store, MemorySecrets) {
    let d = tempdir().unwrap();
    let sec = MemorySecrets::new();
    let s = Store::open_with(d.path().join("data"), Arc::new(sec.clone())).unwrap();
    (d, s, sec)
}

#[test]
fn the_key_goes_in_the_secure_store_and_not_in_a_file() {
    let (_d, s, sec) = rig();
    assert!(!s.has_key());
    s.save_key("  AIzaFakeKey123  ").unwrap();
    assert_eq!(sec.peek().as_deref(), Some("AIzaFakeKey123"));
    assert!(!s.root().join("api_key").exists(), "nothing readable is left on disk");
    assert_eq!(s.load_key().unwrap().as_deref(), Some("AIzaFakeKey123"));
    let st = s.key_storage();
    assert_eq!((st.kind, st.note), ("keychain", None));
    assert_eq!(st.place, "the test secure store");
}

#[test]
fn reset_removes_the_key_from_the_secure_store() {
    let (_d, s, sec) = rig();
    s.save_key("AIzaFakeKey123").unwrap();
    s.reset_key().unwrap();
    assert_eq!(sec.peek(), None);
    assert!(!s.has_key());
    assert_eq!(s.load_key().unwrap(), None);
    s.reset_key().unwrap(); // twice is fine
}

#[test]
fn an_old_key_file_moves_into_the_secure_store_and_is_destroyed() {
    let d = tempdir().unwrap();
    let root = d.path().join("data");
    Store::open(&root).unwrap().save_key("AIzaOldFileKey").unwrap(); // saved by an older version
    assert!(root.join("api_key").exists());

    let sec = MemorySecrets::new();
    let s = Store::open_with(&root, Arc::new(sec.clone())).unwrap();
    assert_eq!(s.key_storage().kind, "file", "before the first read it is still in the file");
    assert_eq!(s.load_key().unwrap().as_deref(), Some("AIzaOldFileKey"));
    assert_eq!(sec.peek().as_deref(), Some("AIzaOldFileKey"));
    assert!(!root.join("api_key").exists(), "the file is gone once the move is confirmed");
    assert_eq!(s.key_storage().kind, "keychain");
}

#[test]
fn without_a_secure_store_the_key_falls_back_to_a_private_file_and_says_why() {
    let (_d, s, sec) = rig();
    sec.set_unavailable(true);
    s.save_key("AIzaFakeKey123").unwrap();
    assert_eq!(s.load_key().unwrap().as_deref(), Some("AIzaFakeKey123"));
    let st = s.key_storage();
    assert_eq!(st.kind, "file");
    let note = st.note.expect("the person must be told why");
    assert!(note.contains("isn't available") && note.contains("private file"), "{note}");
    assert!(s.root().join("api_key").exists());
}

#[test]
fn a_key_in_the_fallback_file_moves_to_the_secure_store_once_it_comes_back() {
    let (_d, s, sec) = rig();
    sec.set_unavailable(true);
    s.save_key("AIzaFakeKey123").unwrap();
    sec.set_unavailable(false);
    assert_eq!(s.load_key().unwrap().as_deref(), Some("AIzaFakeKey123"));
    assert_eq!(sec.peek().as_deref(), Some("AIzaFakeKey123"));
    assert!(!s.root().join("api_key").exists());
    assert_eq!(s.key_storage().note, None);
}

#[test]
fn saving_a_new_key_replaces_a_fallback_file() {
    let (_d, s, sec) = rig();
    sec.set_unavailable(true);
    s.save_key("AIzaFirstKey").unwrap();
    sec.set_unavailable(false);
    s.save_key("AIzaSecondKey").unwrap();
    assert_eq!(sec.peek().as_deref(), Some("AIzaSecondKey"));
    assert!(!s.root().join("api_key").exists(), "the old key must not stay behind in a file");
}

#[test]
fn reset_still_wipes_the_file_when_the_secure_store_is_down_and_reports_a_key_it_could_not_remove() {
    let (_d, s, sec) = rig();
    s.save_key("AIzaFakeKey123").unwrap();
    sec.set_unavailable(true);
    // The key is in the secure store, which can't be reached now. Reset must not claim success.
    let err = s.reset_key().unwrap_err();
    assert!(matches!(err, Error::Invalid(m) if m.contains("Couldn't remove the key")));
    sec.set_unavailable(false);
    assert_eq!(sec.peek().as_deref(), Some("AIzaFakeKey123"), "so the person can retry");
    s.reset_key().unwrap();
    assert_eq!(sec.peek(), None);
}

#[test]
fn bad_keys_are_refused_before_they_reach_any_store() {
    let (_d, s, sec) = rig();
    for bad in ["", "   ", "has space", "tab\there", &"x".repeat(600)] {
        assert!(matches!(s.save_key(bad), Err(Error::Invalid(_))), "{bad:?}");
    }
    assert_eq!(sec.peek(), None);
}

#[test]
fn memory_secrets_behave_like_a_store() {
    let m = MemorySecrets::new();
    assert_eq!(m.get().unwrap(), None);
    m.set("a").unwrap();
    assert_eq!(m.get().unwrap().as_deref(), Some("a"));
    m.delete().unwrap();
    m.delete().unwrap();
    assert_eq!(m.get().unwrap(), None);
}
