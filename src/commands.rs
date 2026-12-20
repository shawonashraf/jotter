//! Tauri IPC command handlers for the multi-window Typora 1 shell.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use jotter_document_core::{Bom, LineEnding, Patch, RemotePatch};
use jotter_export_service::{
    ExportOptions, ExportService, ImageOptions, PdfOptions, ResourceMode,
};
use jotter_file_service::{ExternalChange, FileTree, LoadedFile};
use jotter_md::Flavor;
use jotter_theme_service::{ThemeBundle, ThemeInfo};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use crate::export_bridge::{RenderPayload, TauriSvgRenderer};
use crate::menu::MenuRegistry;
use crate::settings::Settings;
use crate::state::{
    AppState, BlockedEntry, OpenTarget, WindowFlags, WindowSession, absolute_path,
    canonicalize_clean, lock, path_starts_with,
};
use crate::windows::{self, ThemeManifest};

static EXPORT_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);
const EXPORT_RENDER_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSnapshot {
    pub label: String,
    pub path: Option<String>,
    pub source: String,
    pub version: u64,
    pub dirty: bool,
    pub bom: Option<&'static str>,
    pub line_ending: String,
    pub workspace_root: Option<String>,
    pub flags: WindowFlags,
    pub flavor: Flavor,
    pub allow_remote: bool,
    pub theme: ThemeManifest,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenOutcome {
    pub action: &'static str,
    pub label: String,
    pub document: Option<DocumentSnapshot>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchResponse {
    pub version: u64,
    pub dirty: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveResponse {
    pub path: String,
    pub version: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReloadResponse {
    pub patch: RemotePatch,
    pub source: String,
    pub version: u64,
    pub dirty: bool,
    pub full_reload: bool,
    pub bom: Option<&'static str>,
    pub line_ending: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResponse {
    pub path: String,
    pub transformations: Vec<String>,
    pub blocked_resources: Vec<String>,
    pub ignored_yaml_settings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameOutcome {
    pub old_path: String,
    pub new_path: String,
    pub current_document: Option<DocumentSnapshot>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteOutcome {
    pub deleted_path: String,
    pub reset_current: bool,
    pub current_document: Option<DocumentSnapshot>,
}

/// Reset a document window session in place to a clean empty Untitled document,
/// preserving its `workspace_root` and UI `flags`.
pub fn reset_session_to_new_document(session: &mut WindowSession) {
    session.path = None;
    session.stamp = None;
    session.document = jotter_document_core::Document::from_utf8("");
}

/// Update open window sessions whose open file equals `old_path` or lives under
/// a renamed directory `old_path`. Returns labels of affected sessions.
pub fn sync_sessions_after_rename(
    sessions: &mut std::collections::HashMap<String, WindowSession>,
    old_path: &Path,
    new_path: &Path,
) -> Vec<String> {
    let mut affected = Vec::new();
    for (label, session) in sessions.iter_mut() {
        let Some(current) = session.path.clone() else {
            continue;
        };
        let canonical_current = canonicalize_clean(&current).unwrap_or(current);
        if paths_equal(&canonical_current, old_path) {
            session.path = Some(new_path.to_path_buf());
            affected.push(label.clone());
        } else if path_starts_with(&canonical_current, old_path)
            && let Ok(rel) = strip_prefix_case_aware(&canonical_current, old_path)
        {
            session.path = Some(new_path.join(rel));
            affected.push(label.clone());
        }
    }
    affected
}

/// Update open window sessions whose open file equals `deleted_path` or lived
/// under a deleted directory `deleted_path`. Resets the calling window to a
/// clean Untitled document and detaches paths in any other affected windows.
pub fn sync_sessions_after_delete(
    sessions: &mut std::collections::HashMap<String, WindowSession>,
    deleted_path: &Path,
    caller_label: &str,
) -> (Vec<String>, bool) {
    let mut affected = Vec::new();
    let mut reset_current = false;
    for (label, session) in sessions.iter_mut() {
        let Some(current) = session.path.clone() else {
            continue;
        };
        let canonical_current = canonicalize_clean(&current).unwrap_or(current);
        if paths_equal(&canonical_current, deleted_path)
            || path_starts_with(&canonical_current, deleted_path)
        {
            if label == caller_label {
                reset_session_to_new_document(session);
                reset_current = true;
            } else {
                session.path = None;
                session.stamp = None;
            }
            affected.push(label.clone());
        }
    }
    (affected, reset_current)
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
    } else {
        a == b
    }
}

fn strip_prefix_case_aware(path: &Path, prefix: &Path) -> Result<PathBuf, ()> {
    if let Ok(rel) = path.strip_prefix(prefix) {
        return Ok(rel.to_path_buf());
    }
    if cfg!(windows) {
        let p_str = path.to_string_lossy();
        let pre_str = prefix.to_string_lossy();
        let pre_trimmed = pre_str.trim_end_matches(['\\', '/']);
        if p_str.len() > pre_trimmed.len()
            && p_str[..pre_trimmed.len()].eq_ignore_ascii_case(pre_trimmed)
        {
            let rest = p_str[pre_trimmed.len()..].trim_start_matches(['\\', '/']);
            return Ok(PathBuf::from(rest));
        }
    }
    Err(())
}

fn window_workspace_root(state: &AppState, label: &str) -> Result<PathBuf, String> {
    let session_root = lock(&state.sessions)?
        .get(label)
        .and_then(|session| session.workspace_root.clone());
    let root = match session_root {
        Some(root) => Some(root),
        None => lock(&state.settings)?
            .workspace_root
            .as_ref()
            .map(PathBuf::from)
            .filter(|path| path.is_dir()),
    };
    let root = root.ok_or_else(|| "no folder is currently opened".to_string())?;
    canonicalize_clean(&root).map_err(|error| error.to_string())
}

fn bom_name(bom: Option<Bom>) -> Option<&'static str> {
    bom.map(|b| match b {
        Bom::Utf8 => "utf8",
    })
}

fn line_ending_name(ending: LineEnding) -> String {
    format!("{ending:?}")
}

fn snapshot_for(state: &AppState, label: &str) -> Result<DocumentSnapshot, String> {
    let settings = lock(&state.settings)?.clone();
    let theme = windows::theme_manifest_for(state, None)?;
    let sessions = lock(&state.sessions)?;
    let session = sessions
        .get(label)
        .ok_or_else(|| format!("window session not found: {label}"))?;
    Ok(DocumentSnapshot {
        label: session.label.clone(),
        path: session
            .path
            .as_ref()
            .map(|path| path.display().to_string()),
        source: session.document.as_str().to_string(),
        version: session.document.version(),
        dirty: session.document.is_dirty(),
        bom: bom_name(session.document.bom()),
        line_ending: line_ending_name(session.document.line_ending()),
        workspace_root: session
            .workspace_root
            .as_ref()
            .map(|path| path.display().to_string()),
        flags: session.flags,
        flavor: settings.flavor,
        allow_remote: settings.allow_remote,
        theme,
    })
}

fn ensure_session_exists(state: &AppState, label: &str) -> Result<(), String> {
    let show_status_bar = lock(&state.settings)?.show_status_bar;
    let mut sessions = lock(&state.sessions)?;
    sessions
        .entry(label.to_string())
        .or_insert_with(|| WindowSession::new(label, show_status_bar));
    Ok(())
}

fn refresh_recents_ui(app: &AppHandle, state: &AppState) {
    let _ = lock(&state.files).map(|files| files.save_recents());
    if let Some(registry) = app.try_state::<MenuRegistry>()
        && let Ok(files) = state.files.lock()
    {
        registry.refresh_recents_menu(app, files.recent_files());
    }
}

pub(crate) fn open_path_for_window(
    app: &AppHandle,
    state: &AppState,
    current_label: &str,
    raw_path: &Path,
    approve_parent: bool,
    prefer_current: bool,
) -> Result<OpenOutcome, String> {
    let path = absolute_path(raw_path)?;
    if approve_parent {
        state.approve_path_parent(&path)?;
    }
    lock(&state.ipc)?
        .validate_path(&path)
        .map_err(|error| error.to_string())?;

    let target = state.plan_open_target_in_current(current_label, &path, prefer_current);
    match target {
        OpenTarget::FocusExisting(existing_label) => {
            if let Some(window) = app.get_webview_window(&existing_label) {
                let _ = window.set_focus();
            }
            let doc = snapshot_for(state, &existing_label).ok();
            Ok(OpenOutcome {
                action: "focused",
                label: existing_label,
                document: doc,
            })
        }
        OpenTarget::ReuseCurrent(label) => {
            let loaded = lock(&state.files)?
                .read(&path)
                .map_err(|error| error.to_string())?;
            let show_status_bar = lock(&state.settings)?.show_status_bar;
            {
                let mut sessions = lock(&state.sessions)?;
                let session = sessions
                    .entry(label.clone())
                    .or_insert_with(|| WindowSession::new(&label, show_status_bar));
                session.path = Some(loaded.path);
                session.document = loaded.document;
                session.stamp = Some(loaded.stamp);
            }
            windows::update_window_title(app, &label);
            refresh_recents_ui(app, state);
            let doc = snapshot_for(state, &label)?;
            Ok(OpenOutcome {
                action: "loaded",
                label,
                document: Some(doc),
            })
        }
        OpenTarget::NewWindow(new_label) => {
            let loaded = lock(&state.files)?
                .read(&path)
                .map_err(|error| error.to_string())?;
            let show_status_bar = lock(&state.settings)?.show_status_bar;
            {
                let mut sessions = lock(&state.sessions)?;
                let inherited_workspace = sessions
                    .get(current_label)
                    .and_then(|session| session.workspace_root.clone());
                let mut session = WindowSession::new(&new_label, show_status_bar);
                session.path = Some(loaded.path);
                session.document = loaded.document;
                session.stamp = Some(loaded.stamp);
                session.workspace_root = inherited_workspace;
                sessions.insert(new_label.clone(), session);
            }
            if let Err(error) = windows::create_document_window(app, &new_label) {
                if let Ok(mut sessions) = state.sessions.lock() {
                    sessions.remove(&new_label);
                }
                return Err(error.to_string());
            }
            refresh_recents_ui(app, state);
            let doc = snapshot_for(state, &new_label)?;
            Ok(OpenOutcome {
                action: "opened_new_window",
                label: new_label,
                document: Some(doc),
            })
        }
    }
}

fn write_file_atomic(target: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let file_name = target
        .file_name()
        .ok_or_else(|| "export path has no file name".to_string())?
        .to_string_lossy();
    let temp = target.with_file_name(format!(
        ".{file_name}.jotter-tmp-{}-{}",
        std::process::id(),
        EXPORT_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| -> Result<(), String> {
        fs::write(&temp, bytes).map_err(|error| error.to_string())?;
        fs::OpenOptions::new()
            .write(true)
            .open(&temp)
            .and_then(|file| file.sync_all())
            .map_err(|error| error.to_string())?;
        fs::rename(&temp, target).map_err(|error| error.to_string())?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[tauri::command]
pub fn app_info() -> AppInfo {
    AppInfo {
        name: "Jotter".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

#[tauri::command]
pub fn initial_document(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<DocumentSnapshot, String> {
    let label = window.label();
    ensure_session_exists(state.inner(), label)?;
    windows::update_window_title(window.app_handle(), label);
    snapshot_for(state.inner(), label)
}

#[tauri::command]
pub fn apply_patch(
    window: WebviewWindow,
    state: State<'_, AppState>,
    patch: Patch,
) -> Result<PatchResponse, String> {
    let label = window.label();
    let (version, dirty) = {
        let mut sessions = lock(&state.sessions)?;
        let session = sessions
            .get_mut(label)
            .ok_or_else(|| format!("window session not found: {label}"))?;
        let version = session
            .document
            .apply(&patch)
            .map_err(|error| error.to_string())?;
        (version, session.document.is_dirty())
    };
    windows::update_window_title(window.app_handle(), label);
    Ok(PatchResponse { version, dirty })
}

#[tauri::command]
pub fn replace_source(
    window: WebviewWindow,
    state: State<'_, AppState>,
    source: String,
) -> Result<RemotePatch, String> {
    let label = window.label();
    let flavor = lock(&state.settings)?.flavor;
    let patch = {
        let mut sessions = lock(&state.sessions)?;
        let session = sessions
            .get_mut(label)
            .ok_or_else(|| format!("window session not found: {label}"))?;
        session
            .document
            .replace_all(&source, &flavor)
            .map_err(|error| error.to_string())?
    };
    windows::update_window_title(window.app_handle(), label);
    Ok(patch)
}

#[tauri::command]
pub fn new_document(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<DocumentSnapshot, String> {
    let label = window.label();
    {
        let mut sessions = lock(&state.sessions)?;
        let session = sessions
            .get_mut(label)
            .ok_or_else(|| format!("window session not found: {label}"))?;
        reset_session_to_new_document(session);
    }
    windows::update_window_title(&app, label);
    snapshot_for(state.inner(), label)
}

#[tauri::command]
pub async fn open_file_dialog(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<OpenOutcome>, String> {
    let current_label = window.label().to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Markdown", &["md", "markdown", "mdown", "txt"])
            .pick_file()
        else {
            return Ok(None);
        };
        let state = app.state::<AppState>();
        open_path_for_window(&app, state.inner(), &current_label, &path, true, false).map(Some)
    })
    .await
    .map_err(|error| format!("open_file_dialog task failed: {error}"))?
}

#[tauri::command]
pub async fn open_path(
    app: AppHandle,
    window: WebviewWindow,
    path: String,
    in_current_window: Option<bool>,
) -> Result<OpenOutcome, String> {
    let current_label = window.label().to_string();
    let prefer_current = in_current_window.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        open_path_for_window(
            &app,
            state.inner(),
            &current_label,
            Path::new(&path),
            false,
            prefer_current,
        )
    })
    .await
    .map_err(|error| format!("open_path task failed: {error}"))?
}

#[tauri::command]
pub fn pick_folder_dialog() -> Result<Option<String>, String> {
    let Some(dir) = rfd::FileDialog::new().pick_folder() else {
        return Ok(None);
    };
    let canonical = canonicalize_clean(&dir).map_err(|error| error.to_string())?;
    if !canonical.is_dir() {
        return Err(format!("not a directory: {}", canonical.display()));
    }
    Ok(Some(canonical.display().to_string()))
}

#[tauri::command]
pub fn open_folder_dialog(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Option<FileTree>, String> {
    let Some(dir) = rfd::FileDialog::new().pick_folder() else {
        return Ok(None);
    };
    let canonical = canonicalize_clean(&dir).map_err(|error| error.to_string())?;
    if !canonical.is_dir() {
        return Err(format!("not a directory: {}", canonical.display()));
    }
    state.approve_root(canonical.clone())?;
    {
        let mut sessions = lock(&state.sessions)?;
        if let Some(session) = sessions.get_mut(window.label()) {
            session.workspace_root = Some(canonical.clone());
        }
    }
    lock(&state.settings)?.workspace_root = Some(canonical.display().to_string());
    state.persist_settings()?;
    lock(&state.files)?
        .list_tree(&canonical)
        .map(Some)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn list_files(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Option<FileTree>, String> {
    let session_root = lock(&state.sessions)?
        .get(window.label())
        .and_then(|session| session.workspace_root.clone());
    let root = match session_root {
        Some(root) => Some(root),
        None => lock(&state.settings)?
            .workspace_root
            .as_ref()
            .map(PathBuf::from)
            .filter(|path| path.is_dir()),
    };
    let Some(root) = root else {
        return Ok(None);
    };
    lock(&state.files)?
        .list_tree(&root)
        .map(Some)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn recent_files(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    Ok(lock(&state.files)?
        .recent_files()
        .iter()
        .map(|path| path.display().to_string())
        .collect())
}

#[tauri::command]
pub fn create_file(
    window: WebviewWindow,
    state: State<'_, AppState>,
    parent_dir: Option<String>,
    name: String,
) -> Result<String, String> {
    let workspace_root = window_workspace_root(state.inner(), window.label())?;
    let target_dir = match parent_dir.as_deref().filter(|p| !p.trim().is_empty()) {
        Some(raw) => {
            let abs = absolute_path(Path::new(raw))?;
            let canonical = canonicalize_clean(&abs).map_err(|error| error.to_string())?;
            if !path_starts_with(&canonical, &workspace_root) {
                return Err("target folder is outside the opened workspace".to_string());
            }
            canonical
        }
        None => workspace_root,
    };
    state.approve_root(target_dir.clone())?;
    let created = lock(&state.files)?
        .create_file(&target_dir, &name)
        .map_err(|error| error.to_string())?;
    Ok(created.display().to_string())
}

#[tauri::command]
pub fn create_folder(
    window: WebviewWindow,
    state: State<'_, AppState>,
    parent_dir: Option<String>,
    name: String,
) -> Result<String, String> {
    let workspace_root = window_workspace_root(state.inner(), window.label())?;
    let target_dir = match parent_dir.as_deref().filter(|p| !p.trim().is_empty()) {
        Some(raw) => {
            let abs = absolute_path(Path::new(raw))?;
            let canonical = canonicalize_clean(&abs).map_err(|error| error.to_string())?;
            if !path_starts_with(&canonical, &workspace_root) {
                return Err("target folder is outside the opened workspace".to_string());
            }
            canonical
        }
        None => workspace_root,
    };
    state.approve_root(target_dir.clone())?;
    let created = lock(&state.files)?
        .create_dir(&target_dir, &name)
        .map_err(|error| error.to_string())?;
    Ok(created.display().to_string())
}

#[tauri::command]
pub fn rename_entry(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    path: String,
    new_name: String,
) -> Result<RenameOutcome, String> {
    let label = window.label();
    let workspace_root = window_workspace_root(state.inner(), label)?;
    let abs = absolute_path(Path::new(&path))?;
    let canonical_old = canonicalize_clean(&abs).map_err(|error| error.to_string())?;
    if paths_equal(&canonical_old, &workspace_root)
        || !path_starts_with(&canonical_old, &workspace_root)
    {
        return Err("cannot rename outside the opened workspace".to_string());
    }
    let canonical_new = lock(&state.files)?
        .rename_path(&canonical_old, &new_name)
        .map_err(|error| error.to_string())?;

    let affected = {
        let mut sessions = lock(&state.sessions)?;
        sync_sessions_after_rename(&mut sessions, &canonical_old, &canonical_new)
    };
    for affected_label in &affected {
        windows::update_window_title(&app, affected_label);
        if affected_label != label
            && let Ok(doc) = snapshot_for(state.inner(), affected_label)
        {
            let _ = app.emit_to(affected_label, "document-opened", doc);
        }
    }
    let current_document = if affected.iter().any(|l| l == label) {
        Some(snapshot_for(state.inner(), label)?)
    } else {
        None
    };

    Ok(RenameOutcome {
        old_path: canonical_old.display().to_string(),
        new_path: canonical_new.display().to_string(),
        current_document,
    })
}

#[tauri::command]
pub fn delete_entry(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    path: String,
) -> Result<DeleteOutcome, String> {
    let label = window.label();
    let workspace_root = window_workspace_root(state.inner(), label)?;
    let abs = absolute_path(Path::new(&path))?;
    let canonical_target = canonicalize_clean(&abs).map_err(|error| error.to_string())?;
    if paths_equal(&canonical_target, &workspace_root)
        || !path_starts_with(&canonical_target, &workspace_root)
    {
        return Err("cannot delete outside the opened workspace".to_string());
    }
    lock(&state.files)?
        .delete_path(&canonical_target)
        .map_err(|error| error.to_string())?;

    let (affected, reset_current) = {
        let mut sessions = lock(&state.sessions)?;
        sync_sessions_after_delete(&mut sessions, &canonical_target, label)
    };
    for affected_label in &affected {
        windows::update_window_title(&app, affected_label);
        if affected_label != label
            && let Ok(doc) = snapshot_for(state.inner(), affected_label)
        {
            let _ = app.emit_to(affected_label, "document-opened", doc);
        }
    }
    let current_document = if reset_current {
        Some(snapshot_for(state.inner(), label)?)
    } else {
        None
    };

    Ok(DeleteOutcome {
        deleted_path: canonical_target.display().to_string(),
        reset_current,
        current_document,
    })
}

#[tauri::command]
pub fn save_document(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<SaveResponse, String> {
    let label = window.label();
    let (path, document, expected) = {
        let sessions = lock(&state.sessions)?;
        let session = sessions
            .get(label)
            .ok_or_else(|| format!("window session not found: {label}"))?;
        let path = session
            .path
            .clone()
            .ok_or_else(|| "no file path; use Save As".to_string())?;
        let expected = session
            .stamp
            .clone()
            .ok_or_else(|| "no file stamp; use Save As".to_string())?;
        (path, session.document.clone(), expected)
    };
    let stamp = lock(&state.files)?
        .save(&path, &document, &expected)
        .map_err(|error| error.to_string())?;
    let version = {
        let mut sessions = lock(&state.sessions)?;
        let session = sessions
            .get_mut(label)
            .ok_or_else(|| format!("window session not found: {label}"))?;
        session.stamp = Some(stamp);
        session.document.mark_saved(document.version());
        session.document.version()
    };
    refresh_recents_ui(&app, state.inner());
    windows::update_window_title(&app, label);
    Ok(SaveResponse {
        path: path.display().to_string(),
        version,
    })
}

#[tauri::command]
pub fn save_document_as(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    path: Option<String>,
) -> Result<Option<SaveResponse>, String> {
    let label = window.label();
    let (target_path, approved_by_dialog) = match path {
        Some(raw) => (absolute_path(Path::new(&raw))?, false),
        None => {
            let Some(chosen) = rfd::FileDialog::new()
                .add_filter("Markdown", &["md", "markdown", "txt"])
                .set_file_name("untitled.md")
                .save_file()
            else {
                return Ok(None);
            };
            (chosen, true)
        }
    };

    if approved_by_dialog {
        state.approve_path_parent(&target_path)?;
    }
    lock(&state.ipc)?
        .validate_path(&target_path)
        .map_err(|error| error.to_string())?;

    let document = {
        let sessions = lock(&state.sessions)?;
        sessions
            .get(label)
            .ok_or_else(|| format!("window session not found: {label}"))?
            .document
            .clone()
    };
    let stamp = lock(&state.files)?
        .save_as(&target_path, &document)
        .map_err(|error| error.to_string())?;
    let version = {
        let mut sessions = lock(&state.sessions)?;
        let session = sessions
            .get_mut(label)
            .ok_or_else(|| format!("window session not found: {label}"))?;
        session.path = Some(target_path.clone());
        session.stamp = Some(stamp);
        session.document.mark_saved(document.version());
        session.document.version()
    };
    refresh_recents_ui(&app, state.inner());
    windows::update_window_title(&app, label);
    Ok(Some(SaveResponse {
        path: target_path.display().to_string(),
        version,
    }))
}

/// Sync a reloaded on-disk file into `session`, keeping `patch.version`,
/// `response.version`, and `session.document.version()` strictly consistent
/// even when the file's BOM changes.
pub fn apply_reload_to_session(
    session: &mut WindowSession,
    loaded: LoadedFile,
    flavor: &Flavor,
) -> Result<ReloadResponse, String> {
    let (patch, full_reload) = if session.document.bom() == loaded.document.bom() {
        let patch = session
            .document
            .replace_all(loaded.document.as_str(), flavor)
            .map_err(|error| error.to_string())?;
        session.document.mark_saved(session.document.version());
        (patch, false)
    } else {
        let old_blocks = session.document.blocks().len();
        let parsed = jotter_md::parse(loaded.document.as_str(), flavor);
        let mut next_doc = loaded.document;
        let version = next_doc.version();
        next_doc.mark_saved(version);
        session.document = next_doc;
        (
            RemotePatch {
                version,
                start: 0,
                delete: old_blocks,
                insert: parsed.doc.content,
            },
            true,
        )
    };
    session.stamp = Some(loaded.stamp);
    session.path = Some(loaded.path);
    Ok(ReloadResponse {
        patch,
        source: session.document.as_str().to_string(),
        version: session.document.version(),
        dirty: session.document.is_dirty(),
        full_reload,
        bom: bom_name(session.document.bom()),
        line_ending: line_ending_name(session.document.line_ending()),
    })
}

#[tauri::command]
pub fn reload_document(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<ReloadResponse, String> {
    let label = window.label();
    let path = {
        let sessions = lock(&state.sessions)?;
        sessions
            .get(label)
            .and_then(|session| session.path.clone())
            .ok_or_else(|| "no file is open in this window".to_string())?
    };
    let loaded = lock(&state.files)?
        .read(&path)
        .map_err(|error| error.to_string())?;
    let flavor = lock(&state.settings)?.flavor;

    let response = {
        let mut sessions = lock(&state.sessions)?;
        let session = sessions
            .get_mut(label)
            .ok_or_else(|| format!("window session not found: {label}"))?;
        apply_reload_to_session(session, loaded, &flavor)?
    };
    windows::update_window_title(&app, label);
    Ok(response)
}

#[tauri::command]
pub fn check_external_change(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<&'static str, String> {
    let label = window.label();
    let (path, stamp) = {
        let sessions = lock(&state.sessions)?;
        let session = sessions
            .get(label)
            .ok_or_else(|| format!("window session not found: {label}"))?;
        let path = session
            .path
            .clone()
            .ok_or_else(|| "document has not been saved".to_string())?;
        let stamp = session
            .stamp
            .clone()
            .ok_or_else(|| "document has no file stamp".to_string())?;
        (path, stamp)
    };
    let change = lock(&state.files)?
        .check_external(&path, &stamp)
        .map_err(|error| error.to_string())?;
    Ok(match change {
        ExternalChange::Unchanged => "unchanged",
        ExternalChange::Modified { .. } => "modified",
        ExternalChange::Deleted => "deleted",
    })
}

#[tauri::command]
pub fn list_themes(state: State<'_, AppState>) -> Result<Vec<ThemeInfo>, String> {
    windows::list_theme_infos(state.inner())
}

#[tauri::command]
pub fn theme_manifest(
    state: State<'_, AppState>,
    name: Option<String>,
) -> Result<ThemeManifest, String> {
    windows::theme_manifest_for(state.inner(), name.as_deref())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    Ok(lock(&state.settings)?.clone())
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<Settings, String> {
    let previous = lock(&state.settings)?.clone();
    let saved = state.apply_settings_update(settings)?;

    if previous.themes_dir != saved.themes_dir
        && let Some(registry) = app.try_state::<MenuRegistry>()
    {
        let themes = windows::list_theme_infos(state.inner()).unwrap_or_default();
        let active = state
            .active_theme_name()
            .unwrap_or_else(|_| "jotter-light".to_string());
        registry.refresh_themes_menu(&app, &themes, &active);
    }
    if previous.appearance != saved.appearance
        || previous.theme != saved.theme
        || previous.themes_dir != saved.themes_dir
    {
        windows::emit_theme_changed(&app, state.inner());
    }
    if previous.allow_remote != saved.allow_remote {
        let _ = app.emit("remote-policy-changed", saved.allow_remote);
    }
    let _ = app.emit("settings-changed", saved.clone());
    Ok(saved)
}

#[tauri::command]
pub fn report_blocked_resource(
    state: State<'_, AppState>,
    url: String,
    directive: String,
) -> Result<(), String> {
    state.record_blocked_resource(url, directive);
    Ok(())
}

#[tauri::command]
pub fn blocked_resources(state: State<'_, AppState>) -> Result<Vec<BlockedEntry>, String> {
    Ok(state.blocked_resources())
}

/// Resolve the theme bundle for export. When `styled` is true and no external
/// theme is loaded in `state.theme`, falls back to the bundled clean-room
/// `jotter-light.css` or `jotter-dark.css` matching the active theme/appearance.
pub fn resolve_export_theme(state: &AppState, styled: bool) -> Result<Option<ThemeBundle>, String> {
    if !styled {
        return Ok(None);
    }
    if let Some(theme) = lock(&state.theme)?.clone() {
        return Ok(Some(theme));
    }
    let active_name = state.active_theme_name()?;
    let settings = lock(&state.settings)?.clone();
    let system_dark = *lock(&state.system_dark)?;
    let fallback_name = if active_name == "jotter-dark" {
        "jotter-dark"
    } else if active_name == "jotter-light" {
        "jotter-light"
    } else if settings.appearance == crate::settings::Appearance::Dark
        || (settings.appearance == crate::settings::Appearance::Auto && system_dark)
    {
        "jotter-dark"
    } else {
        "jotter-light"
    };
    Ok(Some(windows::bundled_theme_bundle(fallback_name)))
}

#[tauri::command]
pub async fn export_document(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    format: String,
    destination: Option<String>,
    styled: Option<bool>,
) -> Result<Option<ExportResponse>, String> {
    let format_lower = format.to_ascii_lowercase();
    let (filter_name, ext, default_name, default_styled) = match format_lower.as_str() {
        "html" => ("HTML", "html", "export.html", true),
        "html_plain" => ("HTML", "html", "export.html", false),
        "pdf" => ("PDF", "pdf", "export.pdf", true),
        "png" | "image" => ("PNG image", "png", "export.png", true),
        _ => return Err(format!("unsupported export format: {format}")),
    };
    let styled = styled.unwrap_or(default_styled);

    let (target_path, approved_by_dialog) = match destination {
        Some(raw) => (absolute_path(Path::new(&raw))?, false),
        None => {
            let Some(chosen) = rfd::FileDialog::new()
                .add_filter(filter_name, &[ext])
                .set_file_name(default_name)
                .save_file()
            else {
                return Ok(None);
            };
            (chosen, true)
        }
    };

    if approved_by_dialog {
        state.approve_path_parent(&target_path)?;
    }
    lock(&state.ipc)?
        .validate_path(&target_path)
        .map_err(|error| error.to_string())?;

    let (document, base_dir, theme, settings) = {
        let sessions = lock(&state.sessions)?;
        let session = sessions
            .get(window.label())
            .ok_or_else(|| format!("window session not found: {}", window.label()))?;
        let base_dir = session
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(|| session.workspace_root.clone())
            .or_else(|| target_path.parent().map(Path::to_path_buf));
        let document = session.document.clone();
        drop(sessions);
        let theme = resolve_export_theme(state.inner(), styled)?;
        let settings = lock(&state.settings)?.clone();
        (document, base_dir, theme, settings)
    };

    let options = ExportOptions {
        styled,
        resource_mode: ResourceMode::Standalone,
        allow_remote: settings.allow_remote,
        allow_yaml_export_settings: settings.allow_yaml_export_settings,
        base_dir,
        title: None,
        compatibility_dom: true,
    };

    let assets = ExportService::collect_renderables(&document, &options);
    let app_for_render = app.clone();
    let format_for_export = format_lower.clone();
    let target_for_write = target_path.clone();

    let response = tauri::async_runtime::spawn_blocking(move || -> Result<ExportResponse, String> {
        let renderer = TauriSvgRenderer::render_assets(
            &app_for_render,
            &assets,
            EXPORT_RENDER_TIMEOUT,
        )
        .map_err(|error| error.to_string())?;

        let (bytes, report) = match format_for_export.as_str() {
            "html" | "html_plain" => {
                let output = ExportService::export_html_with_renderer(
                    &document,
                    theme.as_ref(),
                    &options,
                    &renderer,
                )
                .map_err(|error| error.to_string())?;
                (output.html.into_bytes(), output.report)
            }
            "pdf" => {
                let output = ExportService::export_pdf_with_renderer(
                    &document,
                    theme.as_ref(),
                    &options,
                    &PdfOptions::default(),
                    &renderer,
                )
                .map_err(|error| error.to_string())?;
                (output.bytes, output.report)
            }
            "png" | "image" => {
                let output = ExportService::export_png_with_renderer(
                    &document,
                    theme.as_ref(),
                    &options,
                    &ImageOptions::default(),
                    &renderer,
                )
                .map_err(|error| error.to_string())?;
                (output.bytes, output.report)
            }
            _ => unreachable!("export format already validated"),
        };

        write_file_atomic(&target_for_write, &bytes)?;
        Ok(ExportResponse {
            path: target_for_write.display().to_string(),
            transformations: report.transformations,
            blocked_resources: report.blocked_resources,
            ignored_yaml_settings: report.ignored_yaml_settings,
        })
    })
    .await
    .map_err(|error| format!("export task failed: {error}"))??;

    Ok(Some(response))
}

#[tauri::command]
pub fn export_render_complete(
    window: WebviewWindow,
    state: State<'_, AppState>,
    request_id: String,
    payload: RenderPayload,
) -> Result<(), String> {
    if window.label() != request_id {
        return Err("forbidden: caller window does not match export request".to_string());
    }
    let sender = lock(&state.pending_export_renders)?.remove(&request_id);
    if let Some(sender) = sender {
        let _ = sender.send(payload);
    }
    Ok(())
}

#[tauri::command]
pub fn set_window_flags(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    flags: WindowFlags,
) -> Result<WindowFlags, String> {
    let label = window.label();
    {
        let mut sessions = lock(&state.sessions)?;
        let session = sessions
            .get_mut(label)
            .ok_or_else(|| format!("window session not found: {label}"))?;
        session.flags = flags;
    }
    if let Some(registry) = app.try_state::<MenuRegistry>() {
        registry.sync_view_checks(label, &flags);
    }
    let _ = app.emit_to(label, "window-flags-changed", flags);
    Ok(flags)
}

#[tauri::command]
pub fn cancel_close(state: State<'_, AppState>) {
    state.clear_pending_exit();
}

#[tauri::command]
pub fn confirm_close(app: AppHandle, window: WebviewWindow, state: State<'_, AppState>) {
    let label = window.label().to_string();
    if let Ok(mut allow_close) = state.allow_close.lock() {
        allow_close.insert(label.clone());
    }
    if let Ok(mut sessions) = state.sessions.lock() {
        sessions.remove(&label);
    }
    let _ = window.close();
    if state.pending_exit.swap(false, Ordering::Relaxed) {
        windows::handle_exit_request(&app);
    }
}

#[tauri::command]
pub async fn open_preferences(app: AppHandle) -> Result<(), String> {
    windows::open_preferences_window(&app).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn open_about(app: AppHandle) -> Result<(), String> {
    windows::open_about_window(&app).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn new_window(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let label = {
        let sessions = lock(&state.sessions)?;
        state.allocate_window_label(&sessions)
    };
    windows::create_document_window(&app, &label).map_err(|error| error.to_string())?;
    Ok(label)
}
