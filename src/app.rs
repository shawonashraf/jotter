use std::path::{Path, PathBuf};
use std::sync::Mutex;

use jotter_document_core::{Document, LineEnding};
use jotter_export_service::{ExportOptions, ExportService, ResourceMode};
use jotter_file_service::{FileService, FileStamp};
use jotter_ipc::IpcRouter;
use jotter_theme_service::{CssEntry, ThemeBundle, ThemeInfo, ThemeService};
use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::webview::WebviewWindowBuilder;
use tauri::{Emitter, Manager, WebviewUrl, WindowEvent};

use crate::text::{document_from_editor_text, normalize_line_endings};

pub struct CurrentDocument {
    pub path: PathBuf,
    pub document: Document,
    pub stamp: FileStamp,
}

pub struct AppState {
    files: Mutex<FileService>,
    ipc: Mutex<IpcRouter>,
    themes_dir: Mutex<PathBuf>,
    theme: Mutex<Option<ThemeBundle>>,
    current: Mutex<Option<CurrentDocument>>,
}

impl AppState {
    pub fn new(themes_dir: PathBuf) -> Self {
        Self {
            files: Mutex::new(FileService::with_real_fs(Vec::new(), 20)),
            ipc: Mutex::new(IpcRouter::new(Vec::new())),
            themes_dir: Mutex::new(themes_dir),
            theme: Mutex::new(None),
            current: Mutex::new(None),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenResponse {
    pub path: String,
    pub contents: String,
    pub line_ending: String,
    pub has_bom: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SaveResponse {
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportResponse {
    pub path: String,
    pub transformations: Vec<String>,
    pub blocked_resources: Vec<String>,
    pub ignored_yaml_settings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ThemePayload {
    pub name: String,
    pub entries: Vec<CssEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
}

fn lock<T>(mutex: &Mutex<T>) -> Result<std::sync::MutexGuard<'_, T>, String> {
    mutex
        .lock()
        .map_err(|_| "application state lock is poisoned".to_string())
}

fn absolute(path: &Path) -> Result<PathBuf, String> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        std::env::current_dir()
            .map(|dir| dir.join(path))
            .map_err(|error| error.to_string())
    }
}

fn approve_parent(state: &AppState, path: &Path) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("path has no parent directory: {}", path.display()))?;
    lock(&state.files)?.add_allowed_root(parent.to_path_buf());
    lock(&state.ipc)?.add_allowed_root(parent.to_path_buf());
    Ok(())
}

fn validate_path(state: &AppState, path: &Path) -> Result<(), String> {
    lock(&state.ipc)?
        .validate_path(path)
        .map_err(|error| error.to_string())
}

fn open_path_impl(state: &AppState, path: &Path) -> Result<OpenResponse, String> {
    let path = absolute(path)?;
    approve_parent(state, &path)?;
    validate_path(state, &path)?;
    let loaded = lock(&state.files)?
        .read(&path)
        .map_err(|error| error.to_string())?;
    let response = OpenResponse {
        path: loaded.path.display().to_string(),
        contents: loaded.document.as_str().to_string(),
        line_ending: format!("{:?}", loaded.document.line_ending()),
        has_bom: loaded.document.bom().is_some(),
    };
    *lock(&state.current)? = Some(CurrentDocument {
        path: loaded.path,
        document: loaded.document,
        stamp: loaded.stamp,
    });
    Ok(response)
}

fn save_current_impl(state: &AppState, text: &str) -> Result<SaveResponse, String> {
    let mut current_guard = lock(&state.current)?;
    let current = current_guard
        .as_mut()
        .ok_or_else(|| "no document is open".to_string())?;
    let document = document_from_editor_text(&current.document, text)
        .map_err(|error| error.to_string())?;
    let stamp = lock(&state.files)?
        .save(&current.path, &document, &current.stamp)
        .map_err(|error| error.to_string())?;
    current.document = document;
    current.stamp = stamp;
    Ok(SaveResponse {
        path: current.path.display().to_string(),
    })
}

fn save_as_impl(state: &AppState, path: &Path, text: &str) -> Result<SaveResponse, String> {
    let path = absolute(path)?;
    approve_parent(state, &path)?;
    validate_path(state, &path)?;

    let document = {
        let current_guard = lock(&state.current)?;
        match current_guard.as_ref() {
            Some(current) => document_from_editor_text(&current.document, text)
                .map_err(|error| error.to_string())?,
            None => Document::from_utf8(normalize_line_endings(text, LineEnding::Lf)),
        }
    };

    let stamp = lock(&state.files)?
        .save_as(&path, &document)
        .map_err(|error| error.to_string())?;
    *lock(&state.current)? = Some(CurrentDocument {
        path: path.clone(),
        document,
        stamp,
    });
    Ok(SaveResponse {
        path: path.display().to_string(),
    })
}

fn current_document_for(state: &AppState, text: &str) -> Result<Document, String> {
    let current_guard = lock(&state.current)?;
    match current_guard.as_ref() {
        Some(current) => document_from_editor_text(&current.document, text)
            .map_err(|error| error.to_string()),
        None => Ok(Document::from_utf8(normalize_line_endings(
            text,
            LineEnding::Lf,
        ))),
    }
}

fn export_impl(
    state: &AppState,
    text: &str,
    styled: bool,
    destination: &Path,
) -> Result<ExportResponse, String> {
    let destination = absolute(destination)?;
    approve_parent(state, &destination)?;
    validate_path(state, &destination)?;
    let document = current_document_for(state, text)?;
    let theme = lock(&state.theme)?.clone();
    let base_dir = lock(&state.current)?
        .as_ref()
        .and_then(|current| current.path.parent().map(Path::to_path_buf))
        .or_else(|| destination.parent().map(Path::to_path_buf));

    let options = ExportOptions {
        styled,
        resource_mode: ResourceMode::Standalone,
        allow_remote: false,
        allow_yaml_export_settings: false,
        base_dir,
        title: None,
    };
    let output = ExportService::export_html(&document, theme.as_ref(), &options)
        .map_err(|error| error.to_string())?;
    std::fs::write(&destination, output.html.as_bytes()).map_err(|error| error.to_string())?;

    Ok(ExportResponse {
        path: destination.display().to_string(),
        transformations: output.report.transformations,
        blocked_resources: output.report.blocked_resources,
        ignored_yaml_settings: output.report.ignored_yaml_settings,
    })
}

fn preview_impl(state: &AppState, text: &str) -> Result<String, String> {
    let document = current_document_for(state, text)?;
    let theme = lock(&state.theme)?.clone();
    let base_dir = lock(&state.current)?
        .as_ref()
        .and_then(|current| current.path.parent().map(Path::to_path_buf));
    let options = ExportOptions {
        styled: true,
        // The preview is a sandboxed srcdoc, so embed local theme assets
        // rather than relying on unresolved relative URLs.
        resource_mode: ResourceMode::Standalone,
        allow_remote: false,
        allow_yaml_export_settings: false,
        base_dir,
        title: None,
    };
    ExportService::export_html(&document, theme.as_ref(), &options)
        .map(|output| output.html)
        .map_err(|error| error.to_string())
}

fn themes_dir(state: &AppState) -> Result<PathBuf, String> {
    Ok(lock(&state.themes_dir)?.clone())
}

fn list_themes_impl(state: &AppState) -> Result<Vec<ThemeInfo>, String> {
    let dir = themes_dir(state)?;
    match ThemeService::new(&dir).discover() {
        Ok(themes) => Ok(themes),
        Err(jotter_theme_service::ThemeError::ThemesDirNotFound { .. }) => Ok(Vec::new()),
        Err(error) => Err(error.to_string()),
    }
}

fn set_theme_impl(state: &AppState, name: &str) -> Result<ThemePayload, String> {
    let dir = themes_dir(state)?;
    let bundle = ThemeService::new(&dir)
        .load(name)
        .map_err(|error| error.to_string())?;
    let payload = ThemePayload {
        name: bundle.name.clone(),
        entries: bundle.entries.clone(),
    };
    *lock(&state.theme)? = Some(bundle);
    Ok(payload)
}

fn choose_themes_dir_impl(state: &AppState) -> Result<Option<Vec<ThemeInfo>>, String> {
    let Some(dir) = rfd::FileDialog::new().pick_folder() else {
        return Ok(None);
    };
    *lock(&state.themes_dir)? = dir;
    list_themes_impl(state).map(Some)
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        name: "jotter".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

#[tauri::command]
fn open_path(state: tauri::State<'_, AppState>, path: String) -> Result<OpenResponse, String> {
    open_path_impl(state.inner(), Path::new(&path))
}

#[tauri::command]
fn open_dialog(state: tauri::State<'_, AppState>) -> Result<Option<OpenResponse>, String> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Markdown", &["md", "markdown", "mdown", "txt"])
        .pick_file()
    else {
        return Ok(None);
    };
    open_path_impl(state.inner(), &path).map(Some)
}

#[tauri::command]
fn save_current(
    state: tauri::State<'_, AppState>,
    text: String,
) -> Result<SaveResponse, String> {
    save_current_impl(state.inner(), &text)
}

#[tauri::command]
fn save_as_dialog(
    state: tauri::State<'_, AppState>,
    text: String,
) -> Result<Option<SaveResponse>, String> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Markdown", &["md", "markdown", "txt"])
        .set_file_name("untitled.md")
        .save_file()
    else {
        return Ok(None);
    };
    save_as_impl(state.inner(), &path, &text).map(Some)
}

#[tauri::command]
fn export_dialog(
    state: tauri::State<'_, AppState>,
    text: String,
    styled: bool,
) -> Result<Option<ExportResponse>, String> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("HTML", &["html"])
        .set_file_name("export.html")
        .save_file()
    else {
        return Ok(None);
    };
    export_impl(state.inner(), &text, styled, &path).map(Some)
}

#[tauri::command]
fn render_preview(state: tauri::State<'_, AppState>, text: String) -> Result<String, String> {
    preview_impl(state.inner(), &text)
}

#[tauri::command]
fn list_themes(state: tauri::State<'_, AppState>) -> Result<Vec<ThemeInfo>, String> {
    list_themes_impl(state.inner())
}

#[tauri::command]
fn set_theme(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    name: String,
) -> Result<ThemePayload, String> {
    let payload = set_theme_impl(state.inner(), &name)?;
    let _ = app.emit("theme-changed", payload.clone());
    Ok(payload)
}

#[tauri::command]
fn choose_themes_dir(
    state: tauri::State<'_, AppState>,
) -> Result<Option<Vec<ThemeInfo>>, String> {
    choose_themes_dir_impl(state.inner())
}

fn open_dialog_window(
    app: &tauri::AppHandle,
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

fn build_menu(app: &tauri::AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let open = MenuItem::with_id(app, "open", "Open...", true, Some("CmdOrCtrl+O"))?;
    let save = MenuItem::with_id(app, "save", "Save", true, Some("CmdOrCtrl+S"))?;
    let save_as = MenuItem::with_id(
        app,
        "save_as",
        "Save As...",
        true,
        Some("CmdOrCtrl+Shift+S"),
    )?;
    let export_html = MenuItem::with_id(app, "export_html", "Export HTML...", true, None::<&str>)?;
    let export_plain = MenuItem::with_id(
        app,
        "export_html_plain",
        "Export HTML without styles...",
        true,
        None::<&str>,
    )?;
    let file = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &open,
            &save,
            &save_as,
            &PredefinedMenuItem::separator(app)?,
            &export_html,
            &export_plain,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, None)?,
        ],
    )?;

    let toggle_preview = MenuItem::with_id(
        app,
        "toggle_preview",
        "Toggle Preview",
        true,
        Some("CmdOrCtrl+P"),
    )?;
    let reload_preview =
        MenuItem::with_id(app, "reload_preview", "Reload Preview", true, Some("F5"))?;
    let preferences = MenuItem::with_id(
        app,
        "preferences",
        "Preferences...",
        true,
        Some("CmdOrCtrl+,"),
    )?;
    let view = Submenu::with_items(
        app,
        "View",
        true,
        &[&toggle_preview, &reload_preview, &preferences],
    )?;

    let about = MenuItem::with_id(app, "about", "About jotter", true, None::<&str>)?;
    let help = Submenu::with_items(app, "Help", true, &[&about])?;

    Menu::with_items(app, &[&file, &view, &help])
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let themes_dir = std::env::var_os("JOTTER_THEMES_DIR")
                .map(PathBuf::from)
                .or_else(|| {
                    app.path()
                        .app_config_dir()
                        .ok()
                        .map(|dir| dir.join("themes"))
                })
                .unwrap_or_else(|| PathBuf::from("themes"));
            app.manage(AppState::new(themes_dir));

            let menu = build_menu(app.handle())?;
            app.set_menu(menu)?;
            app.on_menu_event(|app, event| match event.id().as_ref() {
                "open" => {
                    let _ = app.emit("menu-open", ());
                }
                "save" => {
                    let _ = app.emit("menu-save", ());
                }
                "save_as" => {
                    let _ = app.emit("menu-save-as", ());
                }
                "export_html" => {
                    let _ = app.emit("menu-export", true);
                }
                "export_html_plain" => {
                    let _ = app.emit("menu-export", false);
                }
                "toggle_preview" => {
                    let _ = app.emit("menu-toggle-preview", ());
                }
                "reload_preview" => {
                    let _ = app.emit("menu-reload-preview", ());
                }
                "preferences" => {
                    let _ = open_dialog_window(
                        app,
                        "preferences",
                        "jotter Preferences",
                        "preferences.html",
                        560.0,
                        480.0,
                        true,
                    );
                }
                "about" => {
                    let _ = open_dialog_window(
                        app,
                        "about",
                        "About jotter",
                        "about.html",
                        440.0,
                        320.0,
                        false,
                    );
                }
                _ => {}
            });

            if let Some(main) = app.get_webview_window("main") {
                let handle = app.handle().clone();
                main.on_window_event(move |event| {
                    if matches!(event, WindowEvent::CloseRequested { .. }) {
                        handle.exit(0);
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            open_path,
            open_dialog,
            save_current,
            save_as_dialog,
            export_dialog,
            render_preview,
            list_themes,
            set_theme,
            choose_themes_dir,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run jotter");
}