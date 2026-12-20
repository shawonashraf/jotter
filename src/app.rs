//! Tauri 2 application bootstrap registering custom protocols, multi-window
//! state, native Typora 1 menus, and IPC commands.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use tauri::Manager;

use crate::commands;
use crate::menu;
use crate::protocols;
use crate::settings::SettingsFile;
use crate::state::{AppState, absolute_path, canonicalize_clean, lock};
use crate::windows;

/// Validate and load a CLI startup Markdown file path into the initial `"main"` window.
/// Rejects missing paths, directories, and sensitive paths without modifying `"main"`.
pub fn open_startup_file(state: &AppState, raw_arg: &OsStr) -> Result<bool, String> {
    if raw_arg.is_empty() {
        return Ok(false);
    }
    let abs = absolute_path(Path::new(raw_arg))?;
    if !abs.is_file() {
        return Err(format!("startup path is not a file: {}", abs.display()));
    }
    let canonical = canonicalize_clean(&abs).map_err(|error| error.to_string())?;
    if jotter_ipc::is_sensitive_path(&canonical) {
        return Err(format!("refusing sensitive startup path: {}", canonical.display()));
    }
    state.approve_path_parent(&canonical)?;
    lock(&state.ipc)?
        .validate_path(&canonical)
        .map_err(|error| error.to_string())?;
    let loaded = lock(&state.files)?
        .read(&canonical)
        .map_err(|error| error.to_string())?;
    let mut sessions = lock(&state.sessions)?;
    let main = sessions
        .get_mut("main")
        .ok_or_else(|| "main window session not found".to_string())?;
    main.path = Some(loaded.path);
    main.document = loaded.document;
    main.stamp = Some(loaded.stamp);
    Ok(true)
}

pub fn run() {
    tauri::Builder::default()
        .register_uri_scheme_protocol("jotter-theme", |ctx, request| {
            let Some(state) = ctx.app_handle().try_state::<AppState>() else {
                return tauri::http::Response::builder()
                    .status(tauri::http::StatusCode::SERVICE_UNAVAILABLE)
                    .body(b"starting".to_vec())
                    .expect("static HTTP error response is valid");
            };
            protocols::theme_protocol_response(state.inner(), &request)
        })
        .register_uri_scheme_protocol("jotter-asset", |ctx, request| {
            let Some(state) = ctx.app_handle().try_state::<AppState>() else {
                return tauri::http::Response::builder()
                    .status(tauri::http::StatusCode::SERVICE_UNAVAILABLE)
                    .body(b"starting".to_vec())
                    .expect("static HTTP error response is valid");
            };
            protocols::asset_protocol_response(state.inner(), ctx.webview_label(), &request)
        })
        .setup(|app| {
            let config_dir = std::env::var_os("JOTTER_CONFIG_DIR")
                .map(PathBuf::from)
                .or_else(|| app.path().app_config_dir().ok());
            let settings_path = config_dir
                .as_ref()
                .map(|directory| directory.join("settings.json"));
            let settings = settings_path
                .as_ref()
                .and_then(|path| SettingsFile::load(path).ok())
                .unwrap_or_default();

            let default_themes_dir = std::env::var_os("JOTTER_THEMES_DIR")
                .map(PathBuf::from)
                .or_else(|| {
                    app.path()
                        .app_config_dir()
                        .ok()
                        .map(|dir| dir.join("themes"))
                })
                .unwrap_or_else(|| PathBuf::from("themes"));
            let themes_dir = settings
                .themes_dir
                .as_deref()
                .filter(|dir| !dir.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| default_themes_dir.clone());

            let system_dark = app
                .get_webview_window("main")
                .and_then(|window| window.theme().ok())
                .is_some_and(|theme| theme == tauri::Theme::Dark);

            let state = AppState::new(themes_dir, settings.clone(), settings_path, system_dark)
                .with_default_themes_dir(default_themes_dir);
            if let Some(config_dir) = config_dir {
                let recents_path = config_dir.join("recents.json");
                let loaded_recents = state
                    .files
                    .lock()
                    .ok()
                    .map(|mut files| {
                        files.set_recents_path(recents_path);
                        let _ = files.load_recents();
                        files.recent_files().to_vec()
                    })
                    .unwrap_or_default();
                for recent in loaded_recents {
                    if !jotter_ipc::is_sensitive_path(&recent) {
                        let _ = state.approve_path_parent(&recent);
                    }
                }
            }
            if let Some(root) = settings
                .workspace_root
                .as_ref()
                .map(PathBuf::from)
                .filter(|path| path.is_dir())
            {
                let _ = state.approve_root(root.clone());
                if let Ok(mut sessions) = state.sessions.lock()
                    && let Some(main) = sessions.get_mut("main")
                {
                    main.workspace_root = Some(root);
                }
            }

            if let Some(arg) = std::env::args_os().nth(1) {
                let _ = open_startup_file(&state, &arg);
            }

            app.manage(state);
            app.manage(menu::MenuRegistry::default());
            app.on_menu_event(|app, event| menu::handle_menu_event(app, event.id().as_ref()));

            if let Some(main) = app.get_webview_window("main") {
                let state = app.state::<AppState>();
                let flags = state
                    .sessions
                    .lock()
                    .ok()
                    .and_then(|sessions| sessions.get("main").map(|s| s.flags))
                    .unwrap_or_default();
                menu::attach_window_menu(app.handle(), &main, state.inner(), &flags)?;
                windows::attach_document_window_handlers(app.handle(), &main);
                windows::update_window_title(app.handle(), "main");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::initial_document,
            commands::apply_patch,
            commands::replace_source,
            commands::open_file_dialog,
            commands::open_path,
            commands::open_folder_dialog,
            commands::pick_folder_dialog,
            commands::list_files,
            commands::recent_files,
            commands::save_document,
            commands::save_document_as,
            commands::reload_document,
            commands::check_external_change,
            commands::list_themes,
            commands::theme_manifest,
            commands::get_settings,
            commands::update_settings,
            commands::report_blocked_resource,
            commands::blocked_resources,
            commands::export_document,
            commands::export_render_complete,
            commands::set_window_flags,
            commands::cancel_close,
            commands::confirm_close,
            commands::open_preferences,
            commands::open_about,
            commands::new_window,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run jotter");
}
