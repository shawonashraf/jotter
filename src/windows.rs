//! Multi-window creation, title formatting, focus tracking, and clean exit
//! handling for Typora 1-style document windows and Preferences/About dialogs.

use std::path::{Path, PathBuf};

use jotter_theme_service::{CssRole, ThemeService};
use serde::Serialize;
use tauri::webview::WebviewWindowBuilder;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WindowEvent};

use crate::menu::{self, MenuRegistry};
use crate::state::{AppState, WindowSession, canonicalize_clean, lock, strip_verbatim_prefix};

pub const BUNDLED_LIGHT_CSS: &str = include_str!("../frontend/public/themes/jotter-light.css");
pub const BUNDLED_DARK_CSS: &str = include_str!("../frontend/public/themes/jotter-dark.css");

/// Construct a [`ThemeBundle`] from the bundled clean-room default theme CSS.
pub fn bundled_theme_bundle(name: &str) -> jotter_theme_service::ThemeBundle {
    let (resolved, css) = if name == "jotter-dark" {
        ("jotter-dark", BUNDLED_DARK_CSS)
    } else {
        ("jotter-light", BUNDLED_LIGHT_CSS)
    };
    jotter_theme_service::ThemeBundle {
        name: resolved.to_string(),
        entries: vec![jotter_theme_service::CssEntry {
            role: CssRole::Theme,
            path: None,
            css: css.to_string(),
        }],
        resources: Vec::new(),
        blocked: Vec::new(),
    }
}

/// Theme stylesheet manifest served to the frontend without rewriting CSS bytes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeManifest {
    pub name: String,
    pub source: &'static str,
    pub theme_css_url: Option<String>,
    pub base_user_css_url: Option<String>,
    pub theme_user_css_url: Option<String>,
    pub stylesheets: Vec<String>,
    pub appearance: crate::settings::Appearance,
}

pub fn is_document_window(label: &str) -> bool {
    label != "preferences" && label != "about" && !label.starts_with("export-render-")
}

pub fn window_title(session: &WindowSession) -> String {
    let name = session
        .path
        .as_deref()
        .and_then(Path::file_name)
        .map(|file| file.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Untitled".to_string());
    if session.document.is_dirty() {
        format!("{name} • — Jotter")
    } else {
        format!("{name} — Jotter")
    }
}

pub fn update_window_title(app: &AppHandle, label: &str) {
    let Ok(title) = app
        .state::<AppState>()
        .sessions
        .lock()
        .map(|sessions| sessions.get(label).map(window_title))
    else {
        return;
    };
    if let (Some(title), Some(window)) = (title, app.get_webview_window(label)) {
        let _ = window.set_title(&title);
    }
}

pub fn focused_document_window(app: &AppHandle) -> Option<String> {
    let state = app.state::<AppState>();
    if let Ok(focused) = state.focused_window.lock()
        && let Some(label) = focused.as_deref()
        && is_document_window(label)
        && app.get_webview_window(label).is_some()
    {
        return Some(label.to_string());
    }
    if app.get_webview_window("main").is_some() {
        return Some("main".to_string());
    }
    let mut labels: Vec<String> = app
        .webview_windows()
        .into_keys()
        .filter(|label| is_document_window(label))
        .collect();
    labels.sort();
    labels.into_iter().next()
}

pub fn create_document_window(app: &AppHandle, label: &str) -> tauri::Result<WebviewWindow> {
    let state = app.state::<AppState>();
    let show_status_bar = state
        .settings
        .lock()
        .map(|settings| settings.show_status_bar)
        .unwrap_or(true);
    {
        let mut sessions = state
            .sessions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        sessions
            .entry(label.to_string())
            .or_insert_with(|| WindowSession::new(label, show_status_bar));
    }
    let title = state
        .sessions
        .lock()
        .ok()
        .and_then(|sessions| sessions.get(label).map(window_title))
        .unwrap_or_else(|| "Untitled — Jotter".to_string());

    let flags = state
        .sessions
        .lock()
        .ok()
        .and_then(|sessions| sessions.get(label).map(|s| s.flags))
        .unwrap_or_default();
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(1200.0, 900.0)
        .min_inner_size(640.0, 480.0)
        .resizable(true)
        .build()?;
    menu::attach_window_menu(app, &window, state.inner(), &flags)?;
    attach_document_window_handlers(app, &window);
    let _ = window.set_focus();
    Ok(window)
}

pub fn attach_document_window_handlers(app: &AppHandle, window: &WebviewWindow) {
    let handle = app.clone();
    let label = window.label().to_string();
    window.on_window_event(move |event| match event {
        WindowEvent::Focused(true) => {
            let state = handle.state::<AppState>();
            if let Ok(mut focused) = state.focused_window.lock() {
                *focused = Some(label.clone());
            }
            if let Some(registry) = handle.try_state::<MenuRegistry>()
                && let Ok(sessions) = state.sessions.lock()
                && let Some(session) = sessions.get(&label)
            {
                registry.sync_view_checks(&label, &session.flags);
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            let state = handle.state::<AppState>();
            let allowed = state
                .allow_close
                .lock()
                .map(|mut set| set.remove(&label))
                .unwrap_or(false);
            let dirty = state
                .sessions
                .lock()
                .ok()
                .and_then(|sessions| sessions.get(&label).map(|s| s.document.is_dirty()))
                .unwrap_or(false);
            if dirty && !allowed {
                api.prevent_close();
                if let Some(win) = handle.get_webview_window(&label) {
                    let _ = win.set_focus();
                }
                let _ = handle.emit_to(&label, "close-requested", ());
                return;
            }
            if let Ok(mut sessions) = state.sessions.lock() {
                sessions.remove(&label);
            }
            if let Some(registry) = handle.try_state::<MenuRegistry>() {
                registry.remove(&label);
            }
            let remaining_docs = handle
                .webview_windows()
                .into_keys()
                .any(|other| other != label && is_document_window(&other));
            if !remaining_docs {
                close_helper_windows(&handle);
                handle.exit(0);
            }
        }
        WindowEvent::ThemeChanged(theme) => {
            let dark = theme == &tauri::Theme::Dark;
            let state = handle.state::<AppState>();
            if let Ok(mut system_dark) = state.system_dark.lock() {
                *system_dark = dark;
            }
            let auto = state
                .settings
                .lock()
                .map(|settings| settings.appearance == crate::settings::Appearance::Auto)
                .unwrap_or(false);
            if auto {
                emit_theme_changed(&handle, state.inner());
            }
        }
        _ => {}
    });
}

pub fn close_helper_windows(app: &AppHandle) {
    for (label, window) in app.webview_windows() {
        if !is_document_window(&label) {
            let _ = window.close();
        }
    }
}

pub fn handle_exit_request(app: &AppHandle) {
    let state = app.state::<AppState>();
    let first_dirty = state.sessions.lock().ok().and_then(|sessions| {
        let mut items: Vec<(&String, &WindowSession)> = sessions.iter().collect();
        items.sort_by_key(|(a, _)| *a);
        items
            .into_iter()
            .find(|(_, session)| session.document.is_dirty())
            .map(|(label, _)| label.clone())
    });

    if let Some(label) = first_dirty {
        state
            .pending_exit
            .store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(window) = app.get_webview_window(&label) {
            let _ = window.set_focus();
        }
        let _ = app.emit_to(&label, "close-requested", ());
    } else {
        close_helper_windows(app);
        app.exit(0);
    }
}

fn open_dialog_window(
    app: &AppHandle,
    label: &str,
    title: &str,
    url: &str,
    width: f64,
    height: f64,
    resizable: bool,
) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(label) {
        window.set_focus()?;
        return Ok(());
    }
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
        .title(title)
        .inner_size(width, height)
        .resizable(resizable)
        .minimizable(false)
        .maximizable(false)
        .center()
        .build()?;
    window.set_focus()?;
    Ok(())
}

pub fn open_preferences_window(app: &AppHandle) -> tauri::Result<()> {
    open_dialog_window(
        app,
        "preferences",
        "Jotter Preferences",
        "preferences.html",
        600.0,
        520.0,
        true,
    )
}

pub fn open_about_window(app: &AppHandle) -> tauri::Result<()> {
    open_dialog_window(
        app,
        "about",
        "About Jotter",
        "about.html",
        440.0,
        320.0,
        false,
    )
}

/// Build the `jotter-theme://` stylesheet manifest for `name` (or built-in fallback).
pub fn theme_manifest_for(state: &AppState, name: Option<&str>) -> Result<ThemeManifest, String> {
    let resolved_name = match name {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => state.active_theme_name()?,
    };
    let appearance = lock(&state.settings)?.appearance;
    let themes_dir = lock(&state.themes_dir)?.clone();
    let service = ThemeService::new(&themes_dir);

    match service.load(&resolved_name) {
        Ok(bundle) => {
            let mut theme_css_url = None;
            let mut base_user_css_url = None;
            let mut theme_user_css_url = None;
            let mut stylesheets = Vec::new();

            for entry in &bundle.entries {
                let Some(path) = entry.path.as_deref() else {
                    continue;
                };
                let url = theme_file_url(&themes_dir, path);
                match entry.role {
                    CssRole::Theme => {
                        stylesheets.push(url.clone());
                        theme_css_url = Some(url);
                    }
                    CssRole::BaseUser => {
                        stylesheets.push(url.clone());
                        base_user_css_url = Some(url);
                    }
                    CssRole::ThemeUser => {
                        stylesheets.push(url.clone());
                        theme_user_css_url = Some(url);
                    }
                    CssRole::Basic => {}
                }
            }

            *lock(&state.theme)? = Some(bundle);
            Ok(ThemeManifest {
                name: resolved_name,
                source: "custom-protocol",
                theme_css_url,
                base_user_css_url,
                theme_user_css_url,
                stylesheets,
                appearance,
            })
        }
        Err(jotter_theme_service::ThemeError::ThemesDirNotFound { .. })
        | Err(jotter_theme_service::ThemeError::ThemeNotFound { .. })
            if matches!(resolved_name.as_str(), "jotter-light" | "jotter-dark") =>
        {
            *lock(&state.theme)? = None;
            let url = format!("/themes/{resolved_name}.css");
            Ok(ThemeManifest {
                name: resolved_name,
                source: "builtin",
                theme_css_url: Some(url.clone()),
                base_user_css_url: None,
                theme_user_css_url: None,
                stylesheets: vec![url],
                appearance,
            })
        }
        Err(error) => Err(error.to_string()),
    }
}

pub fn emit_theme_changed(app: &AppHandle, state: &AppState) {
    if let Ok(manifest) = theme_manifest_for(state, None) {
        if let Some(registry) = app.try_state::<MenuRegistry>() {
            registry.sync_theme_checks(&manifest.name);
        }
        let _ = app.emit("theme-changed", manifest);
    }
}

pub fn list_theme_infos(state: &AppState) -> Result<Vec<jotter_theme_service::ThemeInfo>, String> {
    let dir = lock(&state.themes_dir)?.clone();
    match ThemeService::new(&dir).discover() {
        Ok(themes) => Ok(themes),
        Err(jotter_theme_service::ThemeError::ThemesDirNotFound { .. }) => Ok(Vec::new()),
        Err(error) => Err(error.to_string()),
    }
}

/// Origin for the custom `jotter-theme` URI scheme on the current target OS.
/// Windows/Android use `http://<scheme>.localhost`; macOS/Linux use `<scheme>://localhost`.
pub fn theme_protocol_origin() -> &'static str {
    #[cfg(any(target_os = "windows", target_os = "android"))]
    {
        "http://jotter-theme.localhost"
    }
    #[cfg(not(any(target_os = "windows", target_os = "android")))]
    {
        "jotter-theme://localhost"
    }
}

pub fn theme_file_url(themes_dir: &Path, path: &Path) -> String {
    let clean_themes =
        canonicalize_clean(themes_dir).unwrap_or_else(|_| strip_verbatim_prefix(themes_dir.to_path_buf()));
    let clean_path =
        canonicalize_clean(path).unwrap_or_else(|_| strip_verbatim_prefix(path.to_path_buf()));
    let rel: PathBuf = clean_path
        .strip_prefix(&clean_themes)
        .map(Path::to_path_buf)
        .unwrap_or_else(|_| {
            clean_path
                .file_name()
                .map(PathBuf::from)
                .unwrap_or_else(|| clean_path.to_path_buf())
        });
    let encoded: Vec<String> = rel
        .components()
        .map(|component| encode_uri_segment(&component.as_os_str().to_string_lossy()))
        .collect();
    format!("{}/{}", theme_protocol_origin(), encoded.join("/"))
}

fn encode_uri_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
