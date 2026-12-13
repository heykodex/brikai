use brikai_core::{files, Effort, Error, Message, Role, Store};
use tempfile::tempdir;

fn store() -> (tempfile::TempDir, Store) {
    let d = tempdir().unwrap();
    let s = Store::open(d.path().join("data")).unwrap();
    (d, s)
}

#[test]
fn key_is_saved_inside_the_data_folder_and_resets_cleanly() {
    let (_d, s) = store();
    assert!(!s.has_key());
    s.save_key("  AIzaFakeKey123  ").unwrap();
    assert!(s.has_key());
    assert_eq!(s.load_key().unwrap().as_deref(), Some("AIzaFakeKey123"));
    assert!(s.root().join("api_key").starts_with(s.root()));

    s.reset_key().unwrap();
    assert!(!s.has_key());
    assert_eq!(s.load_key().unwrap(), None);
    s.reset_key().unwrap(); // resetting twice is fine
}

#[cfg(unix)]
#[test]
fn key_file_is_readable_only_by_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let (_d, s) = store();
    s.save_key("AIzaFakeKey123").unwrap();
    let mode = std::fs::metadata(s.root().join("api_key")).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn rejects_keys_that_cannot_be_keys() {
    let (_d, s) = store();
    for bad in ["", "   ", "two words", "line\nbreak", &"x".repeat(600)] {
        assert!(matches!(s.save_key(bad), Err(Error::Invalid(_))), "{bad:?}");
    }
    assert!(!s.has_key());
}

#[test]
fn chats_round_trip_and_list_newest_first() {
    let (_d, s) = store();
    let a = s.create_chat("gemini-2.5-flash", Effort::Medium).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    let mut b = s.create_chat("gemini-2.5-pro", Effort::High).unwrap();
    b.messages.push(Message { id: "m1".into(), role: Role::User, text: "hello".into(), ts: 1, error: false, steps: vec![] });
    b.updated += 10;
    s.save_chat(&b).unwrap();

    let list = s.list_chats();
    assert_eq!(list.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), vec![b.id.as_str(), a.id.as_str()]);
    let loaded = s.load_chat(&b.id).unwrap();
    assert_eq!(loaded.messages.len(), 1);
    assert_eq!(loaded.effort, Effort::High);

    s.delete_chat(&a.id).unwrap();
    assert_eq!(s.list_chats().len(), 1);
    assert!(matches!(s.load_chat(&a.id), Err(Error::NotFound)));
}

#[test]
fn chat_ids_cannot_escape_the_chats_folder() {
    let (d, s) = store();
    std::fs::write(d.path().join("secret.json"), "{}").unwrap();
    for id in ["../../secret", "..", "a/b", "a\\b", ""] {
        assert!(matches!(s.load_chat(id), Err(Error::NotFound)), "{id}");
        assert!(s.delete_chat(id).is_err());
    }
    assert!(d.path().join("secret.json").exists());
}

#[test]
fn a_damaged_chat_file_does_not_hide_the_others() {
    let (_d, s) = store();
    let ok = s.create_chat("m", Effort::Low).unwrap();
    std::fs::write(s.root().join("chats").join("broken.json"), "{ not json").unwrap();
    let list = s.list_chats();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, ok.id);
}

#[test]
fn options_are_saved_on_the_chat_and_remembered_for_new_chats() {
    let (_d, s) = store();
    let c = s.create_chat("gemini-2.5-flash", Effort::Medium).unwrap();
    let c = s.set_chat_options(&c.id, "gemini-2.5-pro", Effort::High).unwrap();
    assert_eq!((c.model.as_str(), c.effort), ("gemini-2.5-pro", Effort::High));
    let st = s.load_settings();
    assert_eq!(st.model.as_deref(), Some("gemini-2.5-pro"));
    assert_eq!(st.effort, Effort::High);
}

#[test]
fn memory_adds_dedupes_and_deletes() {
    let (_d, s) = store();
    assert!(s.list_memory().is_empty());
    s.add_memory("I script in Luau with strict types").unwrap();
    let items = s.add_memory("  I script in Luau with strict types ").unwrap();
    assert_eq!(items.len(), 1, "same text is not stored twice");
    let items = s.add_memory("My game is an obby").unwrap();
    assert_eq!(items.len(), 2);
    assert!(matches!(s.add_memory("   "), Err(Error::Invalid(_))));
    let left = s.delete_memory(&items[0].id).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(s.list_memory(), left, "memory persists on disk");
}

#[test]
fn search_finds_titles_and_messages_but_not_errors() {
    let (_d, s) = store();
    let mut c = s.create_chat("m", Effort::Low).unwrap();
    c.title = "Coin pickup bug".into();
    c.messages.push(Message { id: "1".into(), role: Role::User, text: "Why does Touched fire repeatedly?".into(), ts: 1, error: false, steps: vec![] });
    c.messages.push(Message { id: "2".into(), role: Role::Model, text: "quota exceeded secretword".into(), ts: 2, error: true, steps: vec![] });
    s.save_chat(&c).unwrap();

    assert_eq!(s.search("COIN").len(), 1);
    let hits = s.search("touched");
    assert_eq!(hits.len(), 1);
    assert!(hits[0].snippet.contains("Touched"));
    assert!(s.search("secretword").is_empty());
    assert!(s.search("  ").is_empty());
}

#[test]
fn files_are_classified_stored_and_limited() {
    let (_d, s) = store();
    let c = s.create_chat("m", Effort::Low).unwrap();

    let c = s.add_file(&c.id, "C:\\Users\\me\\Game\\CoinService.server.luau", "", b"print('hi')").unwrap();
    assert_eq!(c.files[0].name, "CoinService.server.luau", "path is stripped from the name");
    assert_eq!(c.files[0].text.as_deref(), Some("print('hi')"));

    let c = s.add_file(&c.id, "shot.png", "image/png", &[137, 80, 78, 71, 1, 2, 3]).unwrap();
    assert!(c.files[1].data_b64.is_some() && c.files[1].text.is_none());

    assert!(matches!(s.add_file(&c.id, "tool.exe", "application/x-msdownload", b"MZ"), Err(Error::Invalid(_))));
    assert!(matches!(s.add_file(&c.id, "bad.txt", "text/plain", &[0xff, 0xfe, 0xfd]), Err(Error::Invalid(_))));
    assert!(matches!(s.add_file(&c.id, "empty.txt", "text/plain", b""), Err(Error::Invalid(_))));
    let huge = vec![b'a'; files::MAX_FILE_BYTES + 1];
    assert!(matches!(s.add_file(&c.id, "huge.txt", "text/plain", &huge), Err(Error::Invalid(_))));

    // Total per chat is capped.
    let big = vec![b'a'; files::MAX_FILE_BYTES];
    let c = s.add_file(&c.id, "a.txt", "text/plain", &big).unwrap();
    assert!(matches!(s.add_file(&c.id, "b.txt", "text/plain", &big), Err(Error::Invalid(_))));

    let id = c.files[0].id.clone();
    let c = s.remove_file(&c.id, &id).unwrap();
    assert!(c.files.iter().all(|f| f.id != id));
}

#[test]
fn rename_requires_a_title() {
    let (_d, s) = store();
    let c = s.create_chat("m", Effort::Low).unwrap();
    assert_eq!(s.rename_chat(&c.id, "  Sprint system ").unwrap().title, "Sprint system");
    assert!(s.rename_chat(&c.id, "  ").is_err());
}
