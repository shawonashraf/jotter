use std::collections::HashMap;
use std::fs;

use jotter::app::{apply_startup_csp, load_startup_settings};
use jotter::protocols::{
    DEFAULT_CSP, ProtocolError, STRICT_CSP, asset_protocol_response, build_csp,
    mime_type_for_path, resolve_asset_request, resolve_theme_request, theme_protocol_response,
};
use jotter::settings::Settings;
use jotter::state::{AppState, WindowFlags, WindowSession};
use jotter_document_core::Document;
use tauri::http::{Request, StatusCode, header};

#[test]
fn theme_protocol_serves_exact_bytes_and_blocks_traversal() {
    let temp = tempfile::tempdir().unwrap();
    let themes_dir = temp.path().join("themes");
    let assets_dir = themes_dir.join("github");
    fs::create_dir_all(&assets_dir).unwrap();

    let css = b"/* original */\n@import \"github/sub.css\";\n@font-face { src: url(\"github/font.woff2\"); }\n";
    let font = b"\x00wOF2\x00\x01\x00\x00fake-font-bytes";
    fs::write(themes_dir.join("github.css"), css).unwrap();
    fs::write(assets_dir.join("font.woff2"), font).unwrap();
    fs::write(temp.path().join("secret.txt"), b"top-secret").unwrap();

    let ssh_dir = themes_dir.join(".ssh");
    fs::create_dir_all(&ssh_dir).unwrap();
    fs::write(ssh_dir.join("id_rsa"), b"private-key").unwrap();

    let resolved_css = resolve_theme_request(&themes_dir, "github.css").unwrap();
    assert_eq!(fs::read(&resolved_css).unwrap(), css);

    let resolved_with_slash = resolve_theme_request(&themes_dir, "/github.css?v=1").unwrap();
    assert_eq!(resolved_with_slash, resolved_css);

    let resolved_font = resolve_theme_request(&themes_dir, "github/font.woff2").unwrap();
    assert_eq!(fs::read(&resolved_font).unwrap(), font);

    for bad in [
        "../secret.txt",
        "%2e%2e/secret.txt",
        "..%5csecret.txt",
        ".ssh/id_rsa",
        "github/../../secret.txt",
        "github.css%00.png",
        "C:/Windows/System32/drivers/etc/hosts",
        "//server/share/evil.css",
    ] {
        assert_eq!(
            resolve_theme_request(&themes_dir, bad),
            Err(ProtocolError::Forbidden),
            "expected Forbidden for {bad:?}"
        );
    }

    assert_eq!(
        resolve_theme_request(&themes_dir, "missing.css"),
        Err(ProtocolError::NotFound)
    );
    assert_eq!(
        resolve_theme_request(&themes_dir, "%ZZ.css"),
        Err(ProtocolError::InvalidUri)
    );

    #[cfg(unix)]
    {
        let link = themes_dir.join("escape.css");
        std::os::unix::fs::symlink(temp.path().join("secret.txt"), &link).unwrap();
        assert_eq!(
            resolve_theme_request(&themes_dir, "escape.css"),
            Err(ProtocolError::Forbidden)
        );
    }
    #[cfg(windows)]
    {
        let link = themes_dir.join("escape.css");
        if std::os::windows::fs::symlink_file(temp.path().join("secret.txt"), &link).is_ok() {
            assert_eq!(
                resolve_theme_request(&themes_dir, "escape.css"),
                Err(ProtocolError::Forbidden)
            );
        }
    }
}

#[test]
fn asset_protocol_isolates_windows_and_blocks_sensitive_paths() {
    let temp = tempfile::tempdir().unwrap();
    let dir_a = temp.path().join("dir_a");
    let dir_b = temp.path().join("dir_b");
    fs::create_dir_all(dir_a.join(".aws")).unwrap();
    fs::create_dir_all(dir_a.join(".ssh")).unwrap();
    fs::create_dir_all(&dir_b).unwrap();

    let doc_a = dir_a.join("note.md");
    let doc_b = dir_b.join("other.md");
    let img_a = dir_a.join("img.png");
    let img_b = dir_b.join("img.png");
    fs::write(&doc_a, "# A\n").unwrap();
    fs::write(&doc_b, "# B\n").unwrap();
    fs::write(&img_a, b"png-a").unwrap();
    fs::write(&img_b, b"png-b").unwrap();
    fs::write(dir_a.join(".aws").join("credentials"), b"aws-secret").unwrap();
    fs::write(dir_a.join(".ssh").join("id_rsa"), b"ssh-secret").unwrap();

    let mut sessions = HashMap::new();
    sessions.insert(
        "main".to_string(),
        WindowSession {
            label: "main".to_string(),
            path: Some(doc_a),
            document: Document::from_utf8("# A\n"),
            stamp: None,
            workspace_root: None,
            flags: WindowFlags::default(),
        },
    );
    sessions.insert(
        "doc-2".to_string(),
        WindowSession {
            label: "doc-2".to_string(),
            path: Some(doc_b),
            document: Document::from_utf8("# B\n"),
            stamp: None,
            workspace_root: None,
            flags: WindowFlags::default(),
        },
    );

    let resolved_a = resolve_asset_request(&sessions, "main", "img.png").unwrap();
    assert_eq!(fs::read(&resolved_a).unwrap(), b"png-a");

    let resolved_b = resolve_asset_request(&sessions, "doc-2", "img.png").unwrap();
    assert_eq!(fs::read(&resolved_b).unwrap(), b"png-b");

    let abs_b = img_b.to_string_lossy().to_string();
    for bad in [
        "../dir_b/img.png",
        "%2e%2e/dir_b/img.png",
        "..%5cdir_b%5cimg.png",
        abs_b.as_str(),
        ".aws/credentials",
        ".ssh/id_rsa",
    ] {
        assert_eq!(
            resolve_asset_request(&sessions, "main", bad),
            Err(ProtocolError::Forbidden),
            "expected Forbidden for main requesting {bad:?}"
        );
    }

    assert_eq!(
        resolve_asset_request(&sessions, "doc-2", "../dir_a/img.png"),
        Err(ProtocolError::Forbidden)
    );
    assert_eq!(
        resolve_asset_request(&sessions, "unknown-window", "img.png"),
        Err(ProtocolError::Forbidden)
    );
    assert_eq!(
        resolve_asset_request(&sessions, "main", "missing.png"),
        Err(ProtocolError::NotFound)
    );
}

#[test]
fn mime_types_match_common_theme_and_asset_extensions() {
    assert_eq!(mime_type_for_path("a.css".as_ref()), "text/css; charset=utf-8");
    assert_eq!(mime_type_for_path("a.woff2".as_ref()), "font/woff2");
    assert_eq!(mime_type_for_path("a.ttf".as_ref()), "font/ttf");
    assert_eq!(mime_type_for_path("a.png".as_ref()), "image/png");
    assert_eq!(mime_type_for_path("a.svg".as_ref()), "image/svg+xml");
    assert_eq!(
        mime_type_for_path("a.wasm".as_ref()),
        "application/wasm"
    );
    assert_eq!(
        mime_type_for_path("a.bin".as_ref()),
        "application/octet-stream"
    );
}

#[test]
fn asset_protocol_response_rejects_mismatched_caller_label() {
    let temp = tempfile::tempdir().unwrap();
    let dir_a = temp.path().join("dir_a");
    let dir_b = temp.path().join("dir_b");
    fs::create_dir_all(&dir_a).unwrap();
    fs::create_dir_all(&dir_b).unwrap();

    let doc_a = dir_a.join("a.md");
    let doc_b = dir_b.join("b.md");
    fs::write(&doc_a, "# A\n").unwrap();
    fs::write(&doc_b, "# B\n").unwrap();
    fs::write(dir_a.join("img.png"), b"png-a").unwrap();
    fs::write(dir_b.join("img.png"), b"png-b").unwrap();

    let state = AppState::new(temp.path().to_path_buf(), Settings::default(), None, false);
    {
        let mut sessions = state.sessions.lock().unwrap();
        sessions.insert(
            "main".to_string(),
            WindowSession {
                label: "main".to_string(),
                path: Some(doc_a),
                document: Document::from_utf8("# A\n"),
                stamp: None,
                workspace_root: None,
                flags: WindowFlags::default(),
            },
        );
        sessions.insert(
            "doc-2".to_string(),
            WindowSession {
                label: "doc-2".to_string(),
                path: Some(doc_b),
                document: Document::from_utf8("# B\n"),
                stamp: None,
                workspace_root: None,
                flags: WindowFlags::default(),
            },
        );
    }

    let req_doc2 = Request::builder()
        .uri("http://jotter-asset.localhost/doc-2/img.png")
        .body(Vec::new())
        .unwrap();
    let spoofed = asset_protocol_response(&state, "main", &req_doc2);
    assert_eq!(spoofed.status(), StatusCode::FORBIDDEN);

    let legit_b = asset_protocol_response(&state, "doc-2", &req_doc2);
    assert_eq!(legit_b.status(), StatusCode::OK);
    assert_eq!(legit_b.body(), b"png-b");

    let req_main = Request::builder()
        .uri("http://jotter-asset.localhost/main/img.png")
        .body(Vec::new())
        .unwrap();
    let spoofed_main = asset_protocol_response(&state, "doc-2", &req_main);
    assert_eq!(spoofed_main.status(), StatusCode::FORBIDDEN);

    let legit_a = asset_protocol_response(&state, "main", &req_main);
    assert_eq!(legit_a.status(), StatusCode::OK);
    assert_eq!(legit_a.body(), b"png-a");

    let empty_caller = asset_protocol_response(&state, "", &req_main);
    assert_eq!(empty_caller.status(), StatusCode::FORBIDDEN);
}

#[test]
fn theme_protocol_response_sets_cors_header_for_cross_origin_fonts() {
    let temp = tempfile::tempdir().unwrap();
    let themes_dir = temp.path().join("themes");
    let font_dir = themes_dir.join("ursine");
    fs::create_dir_all(&font_dir).unwrap();
    let font_bytes = b"wOF2-synthetic-font-bytes";
    fs::write(font_dir.join("Adelle-Bold.woff2"), font_bytes).unwrap();
    fs::write(themes_dir.join("ursine-polar.css"), b"body {}\n").unwrap();

    let state = AppState::new(themes_dir, Settings::default(), None, false);

    let font_req = Request::builder()
        .uri("http://jotter-theme.localhost/ursine/Adelle-Bold.woff2")
        .body(Vec::new())
        .unwrap();
    let font_resp = theme_protocol_response(&state, &font_req);
    assert_eq!(font_resp.status(), StatusCode::OK);
    assert_eq!(font_resp.body(), font_bytes);
    assert_eq!(
        font_resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("font/woff2")
    );
    assert_eq!(
        font_resp
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .and_then(|v| v.to_str().ok()),
        Some("*")
    );

    let css_req = Request::builder()
        .uri("http://jotter-theme.localhost/ursine-polar.css")
        .body(Vec::new())
        .unwrap();
    let css_resp = theme_protocol_response(&state, &css_req);
    assert_eq!(css_resp.status(), StatusCode::OK);
    assert_eq!(
        css_resp
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .and_then(|v| v.to_str().ok()),
        Some("*")
    );
}

#[test]
fn csp_allows_remote_by_default_matches_tauri_conf_and_respects_startup_setting() {
    let raw_conf = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tauri.conf.json"))
        .expect("tauri.conf.json should be readable");
    let parsed_conf: serde_json::Value =
        serde_json::from_str(&raw_conf).expect("tauri.conf.json should be valid JSON");
    let conf_csp = parsed_conf["app"]["security"]["csp"]
        .as_str()
        .expect("app.security.csp should be a string");

    assert_eq!(conf_csp, DEFAULT_CSP);
    assert_eq!(build_csp(true), DEFAULT_CSP);
    assert_eq!(build_csp(false), STRICT_CSP);

    // Remote styles, images, fonts, and connections are allowed when enabled;
    // remote scripts are NEVER allowed.
    assert!(DEFAULT_CSP.contains("script-src 'self' 'wasm-unsafe-eval';"));
    assert!(DEFAULT_CSP.contains("style-src 'self' 'unsafe-inline' http://jotter-theme.localhost jotter-theme: https: http:;"));
    assert!(DEFAULT_CSP.contains("img-src 'self' http://jotter-asset.localhost jotter-asset: http://jotter-theme.localhost jotter-theme: data: blob: https: http:;"));
    assert!(DEFAULT_CSP.contains("font-src 'self' http://jotter-theme.localhost jotter-theme: data: https: http:;"));
    assert!(!STRICT_CSP.contains("https:"));

    // Startup config mutation switches CSP based on persisted Settings::allow_remote.
    let temp = tempfile::tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");

    // Missing settings file -> defaults to allow_remote = true.
    let default_loaded = load_startup_settings(Some(temp.path()));
    assert!(default_loaded.allow_remote);

    // Persisted allow_remote = false -> strict CSP at startup.
    let strict_settings = Settings {
        allow_remote: false,
        ..Settings::default()
    };
    jotter::settings::SettingsFile::save(&settings_path, &strict_settings).unwrap();
    let reloaded_strict = load_startup_settings(Some(temp.path()));
    assert!(!reloaded_strict.allow_remote);

    let mut tauri_config: tauri::Config =
        serde_json::from_str(&raw_conf).expect("tauri.conf.json should parse as tauri::Config");
    apply_startup_csp(&mut tauri_config, reloaded_strict.allow_remote);
    assert_eq!(
        tauri_config
            .app
            .security
            .csp
            .as_ref()
            .map(ToString::to_string)
            .as_deref(),
        Some(STRICT_CSP)
    );

    apply_startup_csp(&mut tauri_config, true);
    assert_eq!(
        tauri_config
            .app
            .security
            .csp
            .as_ref()
            .map(ToString::to_string)
            .as_deref(),
        Some(DEFAULT_CSP)
    );
}
