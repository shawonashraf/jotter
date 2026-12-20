use std::fs;
use std::path::PathBuf;

use jotter::menu::TOP_LEVEL_MENUS;
use jotter::settings::{Settings, SettingsFile};
use jotter::state::{AppState, BlockedEntry, OpenTarget, WindowFlags, WindowSession};
use jotter_document_core::{Document, Patch};

#[test]
fn open_file_reuses_pristine_untitled_window_else_opens_new_window() {
    let temp = tempfile::tempdir().unwrap();
    let file_a = temp.path().join("a.md");
    let file_b = temp.path().join("b.md");
    fs::write(&file_a, "# A\n").unwrap();
    fs::write(&file_b, "# B\n").unwrap();

    let state = AppState::new(temp.path().to_path_buf(), Settings::default(), None, false);

    // Pristine empty Untitled window is reused in place.
    assert_eq!(
        state.plan_open_target("main", &file_a),
        OpenTarget::ReuseCurrent("main".to_string())
    );

    // Non-empty Untitled window opens a new window instead.
    {
        let mut sessions = state.sessions.lock().unwrap();
        let main = sessions.get_mut("main").unwrap();
        main.document = Document::from_utf8("draft");
    }
    let target_non_empty = state.plan_open_target("main", &file_a);
    assert!(
        matches!(target_non_empty, OpenTarget::NewWindow(ref label) if label.starts_with("doc-")),
        "expected NewWindow, got {target_non_empty:?}"
    );

    // Dirty empty Untitled window also opens a new window.
    {
        let mut sessions = state.sessions.lock().unwrap();
        let main = sessions.get_mut("main").unwrap();
        let mut doc = Document::from_utf8("x");
        doc.apply(&Patch {
            base_version: 0,
            start: 0,
            delete: 1,
            insert: vec![],
        })
        .unwrap();
        assert!(doc.is_dirty());
        assert!(doc.as_str().is_empty());
        main.document = doc;
    }
    let target_dirty = state.plan_open_target("main", &file_a);
    assert!(
        matches!(target_dirty, OpenTarget::NewWindow(ref label) if label.starts_with("doc-")),
        "expected NewWindow, got {target_dirty:?}"
    );

    // Once file_a is open in "main", opening file_b allocates a new window
    // and opening file_a again focuses "main".
    {
        let mut sessions = state.sessions.lock().unwrap();
        sessions.insert(
            "main".to_string(),
            WindowSession {
                label: "main".to_string(),
                path: Some(file_a.clone()),
                document: Document::from_utf8("# A\n"),
                stamp: None,
                workspace_root: None,
                flags: WindowFlags::default(),
            },
        );
    }
    assert_eq!(
        state.plan_open_target("main", &file_a),
        OpenTarget::FocusExisting("main".to_string())
    );
    let target_second = state.plan_open_target("main", &file_b);
    assert!(
        matches!(target_second, OpenTarget::NewWindow(ref label) if label.starts_with("doc-")),
        "expected NewWindow, got {target_second:?}"
    );
}

#[test]
fn blocked_resource_log_records_csp_violations() {
    let temp = tempfile::tempdir().unwrap();
    let state = AppState::new(temp.path().to_path_buf(), Settings::default(), None, false);

    state.record_blocked_resource(
        "https://example.com/font.woff2".to_string(),
        "font-src".to_string(),
    );
    state.record_blocked_resource(
        "https://example.com/font.woff2".to_string(),
        "font-src".to_string(),
    );
    state.record_blocked_resource(
        "https://cdn.example.com/pic.png".to_string(),
        "img-src".to_string(),
    );

    assert_eq!(
        state.blocked_resources(),
        vec![
            BlockedEntry {
                url: "https://example.com/font.woff2".to_string(),
                directive: "font-src".to_string(),
            },
            BlockedEntry {
                url: "https://cdn.example.com/pic.png".to_string(),
                directive: "img-src".to_string(),
            },
        ]
    );

    let settings = Settings {
        allow_remote: true,
        ..Settings::default()
    };
    let settings_path = temp.path().join("settings.json");
    SettingsFile::save(&settings_path, &settings).unwrap();
    assert!(SettingsFile::load(&settings_path).unwrap().allow_remote);

    // Single-component relative paths must not fail in create_dir_all("").
    let rel_name = format!(".jotter-rel-settings-{}.json", std::process::id());
    let rel_path = PathBuf::from(&rel_name);
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let _cleanup = Cleanup(rel_path.clone());
    SettingsFile::save(&rel_path, &settings).unwrap();
    assert!(SettingsFile::load(&rel_path).unwrap().allow_remote);
}

#[test]
fn top_level_menu_labels_match_typora_1() {
    assert_eq!(
        TOP_LEVEL_MENUS,
        ["File", "Edit", "Paragraph", "Format", "View", "Themes", "Help"]
    );
}
