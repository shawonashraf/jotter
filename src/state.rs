//! Multi-window application state and shared path/lock helpers.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, mpsc};

use jotter_document_core::Document;
use jotter_file_service::{FileService, FileStamp};
use jotter_ipc::IpcRouter;
use jotter_theme_service::ThemeBundle;
use serde::{Deserialize, Serialize};

use crate::export_bridge::RenderPayload;
use crate::settings::{Settings, SettingsFile};

const MAX_BLOCKED_ENTRIES: usize = 1_000;

/// Per-window UI flags mirrored into the native `View` menu checkmarks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WindowFlags {
    pub sidebar: bool,
    pub source_mode: bool,
    pub focus_mode: bool,
    pub typewriter_mode: bool,
    pub read_only: bool,
    pub show_status_bar: bool,
}

impl Default for WindowFlags {
    fn default() -> Self {
        Self {
            sidebar: false,
            source_mode: false,
            focus_mode: false,
            typewriter_mode: false,
            read_only: false,
            show_status_bar: true,
        }
    }
}

/// Independent document session owned by one top-level editor window.
#[derive(Debug, Clone)]
pub struct WindowSession {
    pub label: String,
    pub path: Option<PathBuf>,
    pub document: Document,
    pub stamp: Option<FileStamp>,
    pub workspace_root: Option<PathBuf>,
    pub flags: WindowFlags,
}

impl WindowSession {
    pub fn new(label: impl Into<String>, show_status_bar: bool) -> Self {
        Self {
            label: label.into(),
            path: None,
            document: Document::from_utf8(""),
            stamp: None,
            workspace_root: None,
            flags: WindowFlags {
                show_status_bar,
                ..WindowFlags::default()
            },
        }
    }

    /// True when the window is an untouched, empty Untitled document that Typora 1
    /// reuses in place when opening a file.
    pub fn is_pristine_untitled(&self) -> bool {
        self.path.is_none() && !self.document.is_dirty() && self.document.as_str().is_empty()
    }
}

/// Routing decision when opening a file in Typora 1's multi-window flow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenTarget {
    ReuseCurrent(String),
    FocusExisting(String),
    NewWindow(String),
}

/// Deduplicated record of a remote resource blocked by CSP policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedEntry {
    pub url: String,
    pub directive: String,
}

/// Shared Tauri application state across all document and helper windows.
pub struct AppState {
    pub sessions: Mutex<HashMap<String, WindowSession>>,
    pub files: Mutex<FileService>,
    pub ipc: Mutex<IpcRouter>,
    pub settings: Mutex<Settings>,
    pub settings_path: Mutex<Option<PathBuf>>,
    default_themes_dir: PathBuf,
    pub themes_dir: Mutex<PathBuf>,
    pub theme: Mutex<Option<ThemeBundle>>,
    pub system_dark: Mutex<bool>,
    pub focused_window: Mutex<Option<String>>,
    pub blocked_resources: Mutex<Vec<BlockedEntry>>,
    pub pending_export_renders: Mutex<HashMap<String, mpsc::Sender<RenderPayload>>>,
    pub allow_close: Mutex<HashSet<String>>,
    pub pending_exit: AtomicBool,
    next_window_id: AtomicU64,
}

impl AppState {
    pub fn new(
        themes_dir: PathBuf,
        settings: Settings,
        settings_path: Option<PathBuf>,
        system_dark: bool,
    ) -> Self {
        let mut sessions = HashMap::new();
        sessions.insert(
            "main".to_string(),
            WindowSession::new("main", settings.show_status_bar),
        );
        Self {
            sessions: Mutex::new(sessions),
            files: Mutex::new(FileService::with_real_fs(Vec::new(), 20)),
            ipc: Mutex::new(IpcRouter::new(Vec::new())),
            settings: Mutex::new(settings),
            settings_path: Mutex::new(settings_path),
            default_themes_dir: themes_dir.clone(),
            themes_dir: Mutex::new(themes_dir),
            theme: Mutex::new(None),
            system_dark: Mutex::new(system_dark),
            focused_window: Mutex::new(Some("main".to_string())),
            blocked_resources: Mutex::new(Vec::new()),
            pending_export_renders: Mutex::new(HashMap::new()),
            allow_close: Mutex::new(HashSet::new()),
            pending_exit: AtomicBool::new(false),
            next_window_id: AtomicU64::new(2),
        }
    }

    /// Override the fallback themes directory used when `settings.themes_dir` is cleared.
    pub fn with_default_themes_dir(mut self, default_themes_dir: PathBuf) -> Self {
        self.default_themes_dir = default_themes_dir;
        self
    }

    pub fn default_themes_dir(&self) -> &Path {
        &self.default_themes_dir
    }

    /// Clear a pending `File → Exit` sequence (for example when the user cancels a close prompt).
    pub fn clear_pending_exit(&self) {
        self.pending_exit.store(false, Ordering::Relaxed);
    }

    /// Persist `settings` atomically before updating in-memory state and `themes_dir`.
    pub fn apply_settings_update(&self, settings: Settings) -> Result<Settings, String> {
        let next_themes_dir = settings
            .themes_dir
            .as_deref()
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.default_themes_dir.clone());
        let settings_path = lock(&self.settings_path)?.clone();
        if let Some(path) = settings_path {
            SettingsFile::save(&path, &settings)?;
        }
        *lock(&self.settings)? = settings.clone();
        *lock(&self.themes_dir)? = next_themes_dir;
        Ok(settings)
    }

    /// Allocate a unique document window label (`doc-2`, `doc-3`, ...).
    pub fn allocate_window_label(&self, sessions: &HashMap<String, WindowSession>) -> String {
        loop {
            let id = self.next_window_id.fetch_add(1, Ordering::Relaxed);
            let label = format!("doc-{id}");
            if !sessions.contains_key(&label) {
                return label;
            }
        }
    }

    /// Decide whether opening `path` focuses an existing window, reuses the
    /// current pristine Untitled window, or creates a new document window.
    pub fn plan_open_target(&self, focused_label: &str, path: &Path) -> OpenTarget {
        self.plan_open_target_in_current(focused_label, path, false)
    }

    /// Like [`Self::plan_open_target`], except when `prefer_current` is `true`
    /// (e.g. clicking a file in the sidebar or Quick Open) a clean open window
    /// is reused in place instead of spawning a new window. Dirty windows still
    /// open a new window so unsaved edits are never discarded.
    pub fn plan_open_target_in_current(
        &self,
        focused_label: &str,
        path: &Path,
        prefer_current: bool,
    ) -> OpenTarget {
        let target_key = normalize_for_compare(path);
        let sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let mut existing: Vec<(&String, &WindowSession)> = sessions.iter().collect();
        existing.sort_by_key(|(a, _)| *a);
        for (label, session) in existing {
            if let Some(open_path) = session.path.as_deref()
                && normalize_for_compare(open_path) == target_key
            {
                return OpenTarget::FocusExisting(label.clone());
            }
        }

        if let Some(session) = sessions.get(focused_label)
            && (session.is_pristine_untitled() || (prefer_current && !session.document.is_dirty()))
        {
            return OpenTarget::ReuseCurrent(focused_label.to_string());
        }

        OpenTarget::NewWindow(self.allocate_window_label(&sessions))
    }

    /// Record a CSP-blocked remote resource, deduplicating `(url, directive)` pairs.
    pub fn record_blocked_resource(&self, url: String, directive: String) {
        let mut log = self
            .blocked_resources
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if log
            .iter()
            .any(|entry| entry.url == url && entry.directive == directive)
        {
            return;
        }
        if log.len() >= MAX_BLOCKED_ENTRIES {
            return;
        }
        log.push(BlockedEntry { url, directive });
    }

    pub fn blocked_resources(&self) -> Vec<BlockedEntry> {
        self.blocked_resources
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Resolve the active theme name from current settings and system appearance.
    pub fn active_theme_name(&self) -> Result<String, String> {
        let settings = lock(&self.settings)?;
        let system_dark = *lock(&self.system_dark)?;
        let mut selection = settings.theme.clone();
        selection.appearance = settings.appearance;
        Ok(selection.resolve(system_dark).to_string())
    }

    pub fn persist_settings(&self) -> Result<(), String> {
        let Some(path) = lock(&self.settings_path)?.clone() else {
            return Ok(());
        };
        let settings = lock(&self.settings)?.clone();
        SettingsFile::save(&path, &settings)
    }

    pub fn approve_root(&self, root: PathBuf) -> Result<(), String> {
        let canonical = canonicalize_clean(&root).unwrap_or(root);
        lock(&self.files)?.add_allowed_root(canonical.clone());
        lock(&self.ipc)?.add_allowed_root(canonical);
        Ok(())
    }

    pub fn approve_path_parent(&self, path: &Path) -> Result<PathBuf, String> {
        let parent = path
            .parent()
            .ok_or_else(|| format!("path has no parent directory: {}", path.display()))?
            .to_path_buf();
        self.approve_root(parent.clone())?;
        Ok(parent)
    }
}

pub fn lock<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, String> {
    mutex
        .lock()
        .map_err(|_| "application state lock is poisoned".to_string())
}

pub fn absolute_path(path: &Path) -> Result<PathBuf, String> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        std::env::current_dir()
            .map(|dir| dir.join(path))
            .map_err(|error| error.to_string())
    }
}

pub fn canonicalize_clean(path: &Path) -> std::io::Result<PathBuf> {
    std::fs::canonicalize(path).map(strip_verbatim_prefix)
}

pub fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\")
            && !rest.starts_with("UNC\\")
        {
            return PathBuf::from(rest);
        }
    }
    path
}

pub fn path_starts_with(path: &Path, root: &Path) -> bool {
    if cfg!(windows) {
        let path = path.to_string_lossy().to_lowercase();
        let root = root.to_string_lossy().to_lowercase();
        let root_trimmed = root.trim_end_matches(['\\', '/']);
        path == root
            || path.starts_with(&format!("{root_trimmed}\\"))
            || path.starts_with(&format!("{root_trimmed}/"))
    } else {
        path.starts_with(root)
    }
}

fn normalize_for_compare(path: &Path) -> String {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|dir| dir.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let clean = canonicalize_clean(&abs).unwrap_or(abs);
    if cfg!(windows) {
        clean.to_string_lossy().to_lowercase()
    } else {
        clean.to_string_lossy().into_owned()
    }
}
