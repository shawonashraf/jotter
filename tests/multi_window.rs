use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use jotter::app::open_startup_file;
use jotter::commands::{
    app_info, apply_reload_to_session, reset_session_to_new_document, resolve_export_theme,
    sync_sessions_after_delete, sync_sessions_after_rename,
};
use jotter::menu::TOP_LEVEL_MENUS;
use jotter::settings::{Appearance, Settings, SettingsFile};
use jotter::state::{AppState, BlockedEntry, OpenTarget, WindowFlags, WindowSession};
use jotter::windows::{
    BUNDLED_DARK_CSS, BUNDLED_LIGHT_CSS, theme_file_url, theme_protocol_origin, window_title,
};
use jotter_document_core::{Document, Patch};
use jotter_export_service::{ExportOptions, ExportService};
use jotter_file_service::FileService;
use jotter_md::Flavor;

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

    // Sidebar / Quick Open (`prefer_current = true`) reuses a clean open window in place.
    assert_eq!(
        state.plan_open_target_in_current("main", &file_b, true),
        OpenTarget::ReuseCurrent("main".to_string())
    );

    // If the current window has unsaved edits, `prefer_current = true` still opens a new window
    // rather than discarding dirty changes.
    {
        let mut sessions = state.sessions.lock().unwrap();
        let main = sessions.get_mut("main").unwrap();
        main.document
            .apply(&Patch {
                base_version: 0,
                start: 0,
                delete: 1,
                insert: vec!["# Dirty".to_string()],
            })
            .unwrap();
        assert!(main.document.is_dirty());
    }
    let target_dirty_sidebar = state.plan_open_target_in_current("main", &file_b, true);
    assert!(
        matches!(target_dirty_sidebar, OpenTarget::NewWindow(ref label) if label.starts_with("doc-")),
        "expected NewWindow when current window is dirty, got {target_dirty_sidebar:?}"
    );

    // If file_b is already open in another window, `prefer_current = true` focuses that window.
    {
        let mut sessions = state.sessions.lock().unwrap();
        sessions.insert(
            "doc-2".to_string(),
            WindowSession {
                label: "doc-2".to_string(),
                path: Some(file_b.clone()),
                document: Document::from_utf8("# B\n"),
                stamp: None,
                workspace_root: None,
                flags: WindowFlags::default(),
            },
        );
    }
    assert_eq!(
        state.plan_open_target_in_current("main", &file_b, true),
        OpenTarget::FocusExisting("doc-2".to_string())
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
        allow_remote: false,
        ..Settings::default()
    };
    let settings_path = temp.path().join("settings.json");
    SettingsFile::save(&settings_path, &settings).unwrap();
    assert!(!SettingsFile::load(&settings_path).unwrap().allow_remote);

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
    assert!(!SettingsFile::load(&rel_path).unwrap().allow_remote);
}

#[test]
fn top_level_menu_labels_match_typora_1() {
    assert_eq!(
        TOP_LEVEL_MENUS,
        ["File", "Edit", "Paragraph", "Format", "View", "Themes", "Help"]
    );
}

#[test]
fn reload_document_bom_change_keeps_versions_consistent_and_clean() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("note.md");
    fs::write(&path, "old\n").unwrap();

    let mut files = FileService::with_real_fs(vec![temp.path().to_path_buf()], 10);
    let initial = files.read(&path).unwrap();
    let mut session = WindowSession {
        label: "main".to_string(),
        path: Some(initial.path),
        document: initial.document,
        stamp: Some(initial.stamp),
        workspace_root: None,
        flags: WindowFlags::default(),
    };

    // Dirty the session so version advances to 1.
    session
        .document
        .apply(&Patch {
            base_version: 0,
            start: 0,
            delete: 1,
            insert: vec!["edited".to_string()],
        })
        .unwrap();
    assert!(session.document.is_dirty());
    assert_eq!(session.document.version(), 1);

    // Disk file now has a UTF-8 BOM.
    let mut with_bom = vec![0xEF, 0xBB, 0xBF];
    with_bom.extend_from_slice(b"# New\n");
    fs::write(&path, &with_bom).unwrap();
    let reloaded = files.read(&path).unwrap();

    let resp = apply_reload_to_session(&mut session, reloaded, &Flavor::default()).unwrap();
    assert!(resp.full_reload);
    assert_eq!(resp.bom, Some("utf8"));
    assert!(!resp.dirty);
    assert!(!session.document.is_dirty());
    assert_eq!(resp.patch.version, resp.version);
    assert_eq!(resp.version, session.document.version());

    // Subsequent edits using the reported version must succeed (no StaleVersion).
    session
        .document
        .apply(&Patch {
            base_version: resp.version,
            start: 0,
            delete: 1,
            insert: vec!["# After Reload".to_string()],
        })
        .unwrap();

    // Reloading again with the same BOM uses incremental replace_all.
    fs::write(&path, with_bom).unwrap();
    let same_bom = files.read(&path).unwrap();
    let resp2 = apply_reload_to_session(&mut session, same_bom, &Flavor::default()).unwrap();
    assert!(!resp2.full_reload);
    assert!(!resp2.dirty);
    assert!(!session.document.is_dirty());
    assert_eq!(resp2.patch.version, resp2.version);
    assert_eq!(resp2.version, session.document.version());
}

#[test]
fn cancel_close_clears_pending_exit() {
    let temp = tempfile::tempdir().unwrap();
    let state = AppState::new(temp.path().to_path_buf(), Settings::default(), None, false);

    state.pending_exit.store(true, Ordering::Relaxed);
    assert!(state.pending_exit.load(Ordering::Relaxed));

    state.clear_pending_exit();
    assert!(!state.pending_exit.load(Ordering::Relaxed));
}

#[test]
fn update_settings_persists_before_mutating_and_resets_default_themes_dir() {
    let temp = tempfile::tempdir().unwrap();
    let default_themes = temp.path().join("default-themes");
    let custom_themes = temp.path().join("custom-themes");

    // Failing persistence (target path is an existing directory) leaves state untouched.
    let bad_settings_path = temp.path().join("not-a-file");
    fs::create_dir_all(&bad_settings_path).unwrap();
    let failing_state = AppState::new(
        default_themes.clone(),
        Settings::default(),
        Some(bad_settings_path),
        false,
    );
    let attempted = Settings {
        allow_remote: false,
        themes_dir: Some(custom_themes.display().to_string()),
        ..Settings::default()
    };
    assert!(failing_state.apply_settings_update(attempted).is_err());
    assert!(failing_state.settings.lock().unwrap().allow_remote);
    assert_eq!(
        *failing_state.themes_dir.lock().unwrap(),
        default_themes
    );

    // Valid persistence updates and resets themes_dir to default when cleared.
    let settings_path = temp.path().join("settings.json");
    let state = AppState::new(
        custom_themes.clone(),
        Settings {
            themes_dir: Some(custom_themes.display().to_string()),
            ..Settings::default()
        },
        Some(settings_path.clone()),
        false,
    )
    .with_default_themes_dir(default_themes.clone());

    let cleared_none = Settings {
        themes_dir: None,
        ..Settings::default()
    };
    state.apply_settings_update(cleared_none).unwrap();
    assert_eq!(*state.themes_dir.lock().unwrap(), default_themes);
    assert_eq!(SettingsFile::load(&settings_path).unwrap().themes_dir, None);

    let with_custom = Settings {
        themes_dir: Some(custom_themes.display().to_string()),
        ..Settings::default()
    };
    state.apply_settings_update(with_custom).unwrap();
    assert_eq!(*state.themes_dir.lock().unwrap(), custom_themes);

    let cleared_empty = Settings {
        themes_dir: Some(String::new()),
        ..Settings::default()
    };
    state.apply_settings_update(cleared_empty).unwrap();
    assert_eq!(*state.themes_dir.lock().unwrap(), default_themes);
}

#[test]
fn open_startup_file_loads_valid_markdown_and_rejects_sensitive_or_missing() {
    let temp = tempfile::tempdir().unwrap();
    let state = AppState::new(temp.path().to_path_buf(), Settings::default(), None, false);

    // Missing file and directory are rejected without touching main.
    let missing = temp.path().join("does-not-exist.md");
    assert!(open_startup_file(&state, missing.as_os_str()).is_err());
    assert!(open_startup_file(&state, temp.path().as_os_str()).is_err());
    assert!(state.sessions.lock().unwrap().get("main").unwrap().path.is_none());

    // Sensitive file (.ssh/id_rsa) is rejected without touching main.
    let ssh_dir = temp.path().join(".ssh");
    fs::create_dir_all(&ssh_dir).unwrap();
    let key_file = ssh_dir.join("id_rsa");
    fs::write(&key_file, "synthetic-key\n").unwrap();
    assert!(open_startup_file(&state, key_file.as_os_str()).is_err());
    assert!(state.sessions.lock().unwrap().get("main").unwrap().path.is_none());

    // Valid synthetic Markdown file loads into "main" with expected window title.
    let note = temp.path().join("synthetic.md");
    fs::write(&note, "# Hello\n\nBody.\n").unwrap();
    assert!(open_startup_file(&state, note.as_os_str()).unwrap());
    let sessions = state.sessions.lock().unwrap();
    let main = sessions.get("main").unwrap();
    assert_eq!(main.document.as_str(), "# Hello\n\nBody.\n");
    assert!(main.stamp.is_some());
    assert_eq!(window_title(main), "synthetic.md — Jotter");
    assert_eq!(app_info().name, "Jotter");
}

#[test]
fn styled_export_uses_bundled_default_theme_css_when_state_theme_is_none() {
    let temp = tempfile::tempdir().unwrap();
    let light_state = AppState::new(temp.path().to_path_buf(), Settings::default(), None, false);
    assert!(light_state.theme.lock().unwrap().is_none());

    let light_theme = resolve_export_theme(&light_state, true).unwrap().unwrap();
    let document = Document::from_utf8("# Bundled Export\n\nBody.\n");
    let light_output =
        ExportService::export_html(&document, Some(&light_theme), &ExportOptions::default())
            .unwrap();
    assert!(light_output.html.contains(BUNDLED_LIGHT_CSS.trim()));

    let dark_settings = Settings {
        appearance: Appearance::Dark,
        ..Settings::default()
    };
    let dark_state = AppState::new(temp.path().to_path_buf(), dark_settings, None, true);
    let dark_theme = resolve_export_theme(&dark_state, true).unwrap().unwrap();
    let dark_output =
        ExportService::export_html(&document, Some(&dark_theme), &ExportOptions::default())
            .unwrap();
    assert!(dark_output.html.contains(BUNDLED_DARK_CSS.trim()));

    assert!(resolve_export_theme(&dark_state, false).unwrap().is_none());
}

#[test]
fn theme_file_url_preserves_nested_subdirectories_with_verbatim_prefix() {
    let temp = tempfile::tempdir().unwrap();
    let themes_dir = temp.path().join("themes");
    let nested = themes_dir.join("sub").join("deep");
    fs::create_dir_all(&nested).unwrap();
    let css = nested.join("custom theme.css");
    fs::write(&css, "body {}\n").unwrap();

    #[cfg(windows)]
    let prefixed_themes = PathBuf::from(format!(r"\\?\{}", themes_dir.display()));
    #[cfg(not(windows))]
    let prefixed_themes = themes_dir.clone();

    let url = theme_file_url(&prefixed_themes, &css);
    assert_eq!(
        url,
        format!("{}/sub/deep/custom%20theme.css", theme_protocol_origin())
    );
}

#[test]
fn window_creating_tauri_commands_are_async_to_avoid_windows_webview2_deadlock() {
    // On Windows WebView2, calling WebviewWindowBuilder::build() from a synchronous
    // #[tauri::command] deadlocks the UI thread (new window appears and freezes).
    let commands_rs =
        fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/commands.rs")).unwrap();
    for cmd in [
        "open_path",
        "open_file_dialog",
        "open_preferences",
        "open_about",
        "new_window",
        "export_document",
    ] {
        let async_sig = format!("pub async fn {cmd}(");
        assert!(
            commands_rs.contains(&async_sig),
            "expected `{async_sig}` in src/commands.rs so creating windows never deadlocks WebView2"
        );
    }
}

#[test]
fn file_new_resets_current_window_in_place_without_opening_new_window() {
    let menu_rs = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/menu.rs")).unwrap();
    assert!(
        menu_rs.contains("\"file_new\" => emit(app, &target, \"menu:file:new\", ())"),
        "expected File > New to emit menu:file:new to the focused window instead of opening a new window"
    );
    assert!(
        !menu_rs.contains("\"file_new\" | \"file_new_window\""),
        "File > New must not share the File > New Window branch"
    );

    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().to_path_buf();
    let file = workspace.join("note.md");
    fs::write(&file, "# Old\n").unwrap();

    let mut files = FileService::with_real_fs(vec![workspace.clone()], 10);
    let loaded = files.read(&file).unwrap();
    let flags = WindowFlags {
        sidebar: true,
        source_mode: false,
        focus_mode: true,
        typewriter_mode: false,
        read_only: false,
        show_status_bar: true,
    };
    let mut session = WindowSession {
        label: "main".to_string(),
        path: Some(loaded.path),
        document: loaded.document,
        stamp: Some(loaded.stamp),
        workspace_root: Some(workspace.clone()),
        flags,
    };

    reset_session_to_new_document(&mut session);
    assert!(session.path.is_none());
    assert!(session.stamp.is_none());
    assert_eq!(session.document.as_str(), "");
    assert!(!session.document.is_dirty());
    assert_eq!(session.workspace_root.as_deref(), Some(workspace.as_path()));
    assert_eq!(session.flags, flags);
    assert_eq!(window_title(&session), "Untitled — Jotter");
}

#[test]
fn rename_and_delete_sync_open_window_sessions() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().to_path_buf();
    let folder = root.join("notes");
    let renamed_folder = root.join("archive");
    fs::create_dir_all(&folder).unwrap();
    let file_a = folder.join("a.md");
    let file_b = folder.join("b.md");
    fs::write(&file_a, "# A\n").unwrap();
    fs::write(&file_b, "# B\n").unwrap();

    let mut sessions = std::collections::HashMap::new();
    sessions.insert(
        "main".to_string(),
        WindowSession {
            label: "main".to_string(),
            path: Some(file_a.clone()),
            document: Document::from_utf8("# A\n"),
            stamp: None,
            workspace_root: Some(root.clone()),
            flags: WindowFlags::default(),
        },
    );
    sessions.insert(
        "doc-2".to_string(),
        WindowSession {
            label: "doc-2".to_string(),
            path: Some(file_b.clone()),
            document: Document::from_utf8("# B\n"),
            stamp: None,
            workspace_root: Some(root.clone()),
            flags: WindowFlags::default(),
        },
    );

    // Direct file rename updates only the matching session.
    let file_a_renamed = folder.join("a-renamed.md");
    let affected = sync_sessions_after_rename(&mut sessions, &file_a, &file_a_renamed);
    assert_eq!(affected, vec!["main".to_string()]);
    assert_eq!(
        sessions.get("main").unwrap().path.as_deref(),
        Some(file_a_renamed.as_path())
    );
    assert_eq!(
        sessions.get("doc-2").unwrap().path.as_deref(),
        Some(file_b.as_path())
    );

    // Folder rename updates all sessions pointing inside that folder.
    let mut folder_affected = sync_sessions_after_rename(&mut sessions, &folder, &renamed_folder);
    folder_affected.sort();
    assert_eq!(
        folder_affected,
        vec!["doc-2".to_string(), "main".to_string()]
    );
    assert_eq!(
        sessions.get("main").unwrap().path.as_deref(),
        Some(renamed_folder.join("a-renamed.md").as_path())
    );
    assert_eq!(
        sessions.get("doc-2").unwrap().path.as_deref(),
        Some(renamed_folder.join("b.md").as_path())
    );

    // Deleting a folder resets the caller session to Untitled and detaches other sessions.
    let (mut del_affected, reset_current) =
        sync_sessions_after_delete(&mut sessions, &renamed_folder, "main");
    del_affected.sort();
    assert!(reset_current);
    assert_eq!(del_affected, vec!["doc-2".to_string(), "main".to_string()]);
    assert!(sessions.get("main").unwrap().path.is_none());
    assert_eq!(sessions.get("main").unwrap().document.as_str(), "");
    assert!(sessions.get("doc-2").unwrap().path.is_none());
}
