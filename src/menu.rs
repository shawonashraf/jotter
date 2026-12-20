//! Native Windows OS menu bar matching Typora 1's 7 top-level menus.
//!
//! Menu events are dispatched strictly to the currently focused document window,
//! and View/Themes checkmarks follow window focus via `WindowEvent::Focused(true)`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use jotter_theme_service::ThemeInfo;
use serde::Serialize;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::commands;
use crate::state::{AppState, WindowFlags, lock};
use crate::windows;

/// Exact Typora 1 top-level menu bar labels.
pub const TOP_LEVEL_MENUS: [&str; 7] = [
    "File",
    "Edit",
    "Paragraph",
    "Format",
    "View",
    "Themes",
    "Help",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportMenuPayload {
    format: &'static str,
    styled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ViewTogglePayload {
    flag: &'static str,
    enabled: bool,
}

/// Live handles for dynamically synchronized menu items and submenus.
pub struct MenuHandles {
    sidebar: CheckMenuItem<Wry>,
    source_mode: CheckMenuItem<Wry>,
    focus_mode: CheckMenuItem<Wry>,
    typewriter_mode: CheckMenuItem<Wry>,
    read_only: CheckMenuItem<Wry>,
    status_bar: CheckMenuItem<Wry>,
    recents_submenu: Submenu<Wry>,
    themes_submenu: Submenu<Wry>,
    theme_items: Mutex<Vec<(String, CheckMenuItem<Wry>)>>,
    recent_paths: Mutex<Vec<PathBuf>>,
}

/// Per-window menu registry so each document window owns an independent Win32
/// `HMENU` (preventing closing one window from destroying another's menu bar)
/// and dialog windows (`Preferences`, `About`, `export-render-*`) stay menu-free.
#[derive(Default)]
pub struct MenuRegistry {
    windows: Mutex<HashMap<String, MenuHandles>>,
    recent_paths: Mutex<Vec<PathBuf>>,
}

impl MenuRegistry {
    pub fn insert(&self, label: String, handles: MenuHandles) {
        if let Ok(paths) = handles.recent_paths.lock()
            && let Ok(mut shared) = self.recent_paths.lock()
        {
            *shared = paths.clone();
        }
        if let Ok(mut map) = self.windows.lock() {
            map.insert(label, handles);
        }
    }

    pub fn remove(&self, label: &str) {
        if let Ok(mut map) = self.windows.lock() {
            map.remove(label);
        }
    }

    pub fn sync_view_checks(&self, label: &str, flags: &WindowFlags) {
        if let Ok(map) = self.windows.lock()
            && let Some(handles) = map.get(label)
        {
            sync_view_checks(handles, flags);
        }
    }

    pub fn sync_theme_checks(&self, active_theme: &str) {
        if let Ok(map) = self.windows.lock() {
            for handles in map.values() {
                sync_theme_checks(handles, active_theme);
            }
        }
    }

    pub fn refresh_themes_menu(
        &self,
        app: &AppHandle,
        themes: &[ThemeInfo],
        active_theme: &str,
    ) {
        if let Ok(map) = self.windows.lock() {
            for handles in map.values() {
                let _ = refresh_themes_menu(app, handles, themes, active_theme);
            }
        }
    }

    pub fn refresh_recents_menu(&self, app: &AppHandle, recents: &[PathBuf]) {
        if let Ok(mut shared) = self.recent_paths.lock() {
            *shared = recents.to_vec();
        }
        if let Ok(map) = self.windows.lock() {
            for handles in map.values() {
                let _ = refresh_recents_menu(app, handles, recents);
            }
        }
    }

    pub fn recent_path(&self, index: usize) -> Option<PathBuf> {
        self.recent_paths
            .lock()
            .ok()
            .and_then(|paths| paths.get(index).cloned())
    }
}

pub fn attach_window_menu(
    app: &AppHandle,
    window: &tauri::WebviewWindow,
    state: &AppState,
    flags: &WindowFlags,
) -> tauri::Result<()> {
    let (menu, handles) = build_menu(app, state)?;
    sync_view_checks(&handles, flags);
    #[cfg(target_os = "macos")]
    {
        let _ = app.set_menu(menu)?;
    }
    #[cfg(not(target_os = "macos"))]
    {
        window.set_menu(menu)?;
    }
    if let Some(registry) = app.try_state::<MenuRegistry>() {
        registry.insert(window.label().to_string(), handles);
    }
    Ok(())
}

pub fn build_menu(app: &AppHandle, state: &AppState) -> tauri::Result<(Menu<Wry>, MenuHandles)> {
    // 1. File
    let file_new = MenuItem::with_id(app, "file_new", "New", true, Some("CmdOrCtrl+N"))?;
    let file_new_window = MenuItem::with_id(
        app,
        "file_new_window",
        "New Window",
        true,
        Some("CmdOrCtrl+Shift+N"),
    )?;
    let file_open = MenuItem::with_id(app, "file_open", "Open...", true, Some("CmdOrCtrl+O"))?;
    let file_open_folder =
        MenuItem::with_id(app, "file_open_folder", "Open Folder...", true, None::<&str>)?;
    let recents_submenu = Submenu::with_id(app, "file_open_recent", "Open Recent", true)?;
    let file_save = MenuItem::with_id(app, "file_save", "Save", true, Some("CmdOrCtrl+S"))?;
    let file_save_as = MenuItem::with_id(
        app,
        "file_save_as",
        "Save As...",
        true,
        Some("CmdOrCtrl+Shift+S"),
    )?;
    let file_reload =
        MenuItem::with_id(app, "file_reload", "Reload from Disk", true, None::<&str>)?;
    let export_html = MenuItem::with_id(app, "export_html", "HTML...", true, None::<&str>)?;
    let export_plain = MenuItem::with_id(
        app,
        "export_html_plain",
        "HTML (without styles)...",
        true,
        None::<&str>,
    )?;
    let export_pdf = MenuItem::with_id(app, "export_pdf", "PDF...", true, None::<&str>)?;
    let export_png = MenuItem::with_id(app, "export_png", "Image (PNG)...", true, None::<&str>)?;
    let export_submenu = Submenu::with_items(
        app,
        "Export",
        true,
        &[&export_html, &export_plain, &export_pdf, &export_png],
    )?;
    let file_preferences = MenuItem::with_id(
        app,
        "file_preferences",
        "Preferences...",
        true,
        Some("CmdOrCtrl+,"),
    )?;
    let file_close = MenuItem::with_id(
        app,
        "file_close",
        "Close Window",
        true,
        Some("CmdOrCtrl+W"),
    )?;
    let file_exit = MenuItem::with_id(app, "file_exit", "Exit", true, Some("CmdOrCtrl+Q"))?;
    let file_menu = Submenu::with_items(
        app,
        TOP_LEVEL_MENUS[0],
        true,
        &[
            &file_new,
            &file_new_window,
            &PredefinedMenuItem::separator(app)?,
            &file_open,
            &file_open_folder,
            &recents_submenu,
            &PredefinedMenuItem::separator(app)?,
            &file_save,
            &file_save_as,
            &file_reload,
            &PredefinedMenuItem::separator(app)?,
            &export_submenu,
            &PredefinedMenuItem::separator(app)?,
            &file_preferences,
            &PredefinedMenuItem::separator(app)?,
            &file_close,
            &file_exit,
        ],
    )?;

    // 2. Edit
    let edit_undo = MenuItem::with_id(app, "edit_undo", "Undo", true, Some("CmdOrCtrl+Z"))?;
    let edit_redo = MenuItem::with_id(app, "edit_redo", "Redo", true, Some("CmdOrCtrl+Y"))?;
    let edit_find = MenuItem::with_id(app, "edit_find", "Find...", true, Some("CmdOrCtrl+F"))?;
    let edit_replace =
        MenuItem::with_id(app, "edit_replace", "Replace...", true, Some("CmdOrCtrl+H"))?;
    let edit_menu = Submenu::with_items(
        app,
        TOP_LEVEL_MENUS[1],
        true,
        &[
            &edit_undo,
            &edit_redo,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &edit_find,
            &edit_replace,
        ],
    )?;

    // 3. Paragraph
    let para_h1 = MenuItem::with_id(app, "para_h1", "Heading 1", true, Some("CmdOrCtrl+1"))?;
    let para_h2 = MenuItem::with_id(app, "para_h2", "Heading 2", true, Some("CmdOrCtrl+2"))?;
    let para_h3 = MenuItem::with_id(app, "para_h3", "Heading 3", true, Some("CmdOrCtrl+3"))?;
    let para_h4 = MenuItem::with_id(app, "para_h4", "Heading 4", true, Some("CmdOrCtrl+4"))?;
    let para_h5 = MenuItem::with_id(app, "para_h5", "Heading 5", true, Some("CmdOrCtrl+5"))?;
    let para_h6 = MenuItem::with_id(app, "para_h6", "Heading 6", true, Some("CmdOrCtrl+6"))?;
    let para_paragraph =
        MenuItem::with_id(app, "para_paragraph", "Paragraph", true, Some("CmdOrCtrl+0"))?;
    let para_table = MenuItem::with_id(app, "para_table", "Table", true, None::<&str>)?;
    let para_code = MenuItem::with_id(
        app,
        "para_code_fence",
        "Code Fences",
        true,
        Some("CmdOrCtrl+Shift+K"),
    )?;
    let para_math = MenuItem::with_id(
        app,
        "para_math_block",
        "Math Block",
        true,
        Some("CmdOrCtrl+Shift+M"),
    )?;
    let para_quote = MenuItem::with_id(
        app,
        "para_quote",
        "Quote",
        true,
        Some("CmdOrCtrl+Shift+Q"),
    )?;
    let para_ordered = MenuItem::with_id(
        app,
        "para_ordered_list",
        "Ordered List",
        true,
        Some("CmdOrCtrl+Shift+["),
    )?;
    let para_bullet = MenuItem::with_id(
        app,
        "para_bullet_list",
        "Unordered List",
        true,
        Some("CmdOrCtrl+Shift+]"),
    )?;
    let para_task = MenuItem::with_id(app, "para_task_list", "Task List", true, None::<&str>)?;
    let para_hr = MenuItem::with_id(app, "para_hr", "Horizontal Line", true, None::<&str>)?;
    let para_menu = Submenu::with_items(
        app,
        TOP_LEVEL_MENUS[2],
        true,
        &[
            &para_h1,
            &para_h2,
            &para_h3,
            &para_h4,
            &para_h5,
            &para_h6,
            &para_paragraph,
            &PredefinedMenuItem::separator(app)?,
            &para_table,
            &para_code,
            &para_math,
            &para_quote,
            &PredefinedMenuItem::separator(app)?,
            &para_ordered,
            &para_bullet,
            &para_task,
            &para_hr,
        ],
    )?;

    // 4. Format
    let fmt_bold = MenuItem::with_id(app, "fmt_bold", "Strong", true, Some("CmdOrCtrl+B"))?;
    let fmt_italic = MenuItem::with_id(app, "fmt_italic", "Emphasis", true, Some("CmdOrCtrl+I"))?;
    let fmt_underline =
        MenuItem::with_id(app, "fmt_underline", "Underline", true, Some("CmdOrCtrl+U"))?;
    let fmt_code = MenuItem::with_id(app, "fmt_code", "Code", true, Some("CmdOrCtrl+E"))?;
    let fmt_strike = MenuItem::with_id(
        app,
        "fmt_strike",
        "Strikethrough",
        true,
        Some("Alt+Shift+5"),
    )?;
    let fmt_highlight = MenuItem::with_id(app, "fmt_highlight", "Highlight", true, None::<&str>)?;
    let fmt_superscript =
        MenuItem::with_id(app, "fmt_superscript", "Superscript", true, None::<&str>)?;
    let fmt_subscript = MenuItem::with_id(app, "fmt_subscript", "Subscript", true, None::<&str>)?;
    let fmt_link = MenuItem::with_id(app, "fmt_link", "Hyperlink", true, Some("CmdOrCtrl+K"))?;
    let fmt_image = MenuItem::with_id(
        app,
        "fmt_image",
        "Image",
        true,
        Some("CmdOrCtrl+Shift+I"),
    )?;
    let fmt_inline_math =
        MenuItem::with_id(app, "fmt_inline_math", "Inline Math", true, None::<&str>)?;
    let fmt_clear = MenuItem::with_id(
        app,
        "fmt_clear",
        "Clear Format",
        true,
        Some("CmdOrCtrl+\\"),
    )?;
    let fmt_menu = Submenu::with_items(
        app,
        TOP_LEVEL_MENUS[3],
        true,
        &[
            &fmt_bold,
            &fmt_italic,
            &fmt_underline,
            &fmt_code,
            &fmt_strike,
            &fmt_highlight,
            &fmt_superscript,
            &fmt_subscript,
            &PredefinedMenuItem::separator(app)?,
            &fmt_link,
            &fmt_image,
            &fmt_inline_math,
            &PredefinedMenuItem::separator(app)?,
            &fmt_clear,
        ],
    )?;

    // 5. View
    let initial_status_bar = state
        .settings
        .lock()
        .map(|settings| settings.show_status_bar)
        .unwrap_or(true);
    let view_sidebar = CheckMenuItem::with_id(
        app,
        "view_sidebar",
        "Toggle Sidebar",
        true,
        false,
        Some("CmdOrCtrl+Shift+L"),
    )?;
    let view_source = CheckMenuItem::with_id(
        app,
        "view_source_mode",
        "Source Code Mode",
        true,
        false,
        Some("CmdOrCtrl+/"),
    )?;
    let view_focus = CheckMenuItem::with_id(
        app,
        "view_focus_mode",
        "Focus Mode",
        true,
        false,
        Some("F8"),
    )?;
    let view_typewriter = CheckMenuItem::with_id(
        app,
        "view_typewriter_mode",
        "Typewriter Mode",
        true,
        false,
        Some("F9"),
    )?;
    let view_read_only = CheckMenuItem::with_id(
        app,
        "view_read_only",
        "Read-Only Mode",
        true,
        false,
        None::<&str>,
    )?;
    let view_status_bar = CheckMenuItem::with_id(
        app,
        "view_status_bar",
        "Status Bar",
        true,
        initial_status_bar,
        None::<&str>,
    )?;
    let view_devtools =
        MenuItem::with_id(app, "view_devtools", "Toggle DevTools", true, Some("F12"))?;
    let view_menu = Submenu::with_items(
        app,
        TOP_LEVEL_MENUS[4],
        true,
        &[
            &view_sidebar,
            &view_source,
            &view_focus,
            &view_typewriter,
            &view_read_only,
            &view_status_bar,
            &PredefinedMenuItem::separator(app)?,
            &view_devtools,
        ],
    )?;

    // 6. Themes
    let themes_submenu = Submenu::with_id(app, "themes_menu", TOP_LEVEL_MENUS[5], true)?;

    // 7. Help
    let about = MenuItem::with_id(app, "help_about", "About Jotter", true, None::<&str>)?;
    let help_menu = Submenu::with_items(app, TOP_LEVEL_MENUS[6], true, &[&about])?;

    let menu = Menu::with_items(
        app,
        &[
            &file_menu,
            &edit_menu,
            &para_menu,
            &fmt_menu,
            &view_menu,
            &themes_submenu,
            &help_menu,
        ],
    )?;

    let handles = MenuHandles {
        sidebar: view_sidebar,
        source_mode: view_source,
        focus_mode: view_focus,
        typewriter_mode: view_typewriter,
        read_only: view_read_only,
        status_bar: view_status_bar,
        recents_submenu,
        themes_submenu,
        theme_items: Mutex::new(Vec::new()),
        recent_paths: Mutex::new(Vec::new()),
    };

    let themes = windows::list_theme_infos(state).unwrap_or_default();
    let active_theme = state
        .active_theme_name()
        .unwrap_or_else(|_| "jotter-light".to_string());
    let _ = refresh_themes_menu(app, &handles, &themes, &active_theme);

    let recents = state
        .files
        .lock()
        .map(|files| files.recent_files().to_vec())
        .unwrap_or_default();
    let _ = refresh_recents_menu(app, &handles, &recents);

    Ok((menu, handles))
}

pub fn sync_view_checks(handles: &MenuHandles, flags: &WindowFlags) {
    let _ = handles.sidebar.set_checked(flags.sidebar);
    let _ = handles.source_mode.set_checked(flags.source_mode);
    let _ = handles.focus_mode.set_checked(flags.focus_mode);
    let _ = handles.typewriter_mode.set_checked(flags.typewriter_mode);
    let _ = handles.read_only.set_checked(flags.read_only);
    let _ = handles.status_bar.set_checked(flags.show_status_bar);
}

pub fn sync_theme_checks(handles: &MenuHandles, active_theme: &str) {
    if let Ok(items) = handles.theme_items.lock() {
        for (name, item) in items.iter() {
            let _ = item.set_checked(name.eq_ignore_ascii_case(active_theme));
        }
    }
}

pub fn refresh_themes_menu(
    app: &AppHandle,
    handles: &MenuHandles,
    themes: &[ThemeInfo],
    active_theme: &str,
) -> tauri::Result<()> {
    clear_submenu(&handles.themes_submenu)?;
    let mut items_guard = handles
        .theme_items
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    items_guard.clear();

    let mut names: Vec<String> = vec!["jotter-light".to_string(), "jotter-dark".to_string()];
    for info in themes {
        if !names.iter().any(|existing| existing.eq_ignore_ascii_case(&info.name)) {
            names.push(info.name.clone());
        }
    }

    for name in names {
        let checked = name.eq_ignore_ascii_case(active_theme);
        let item = CheckMenuItem::with_id(
            app,
            format!("theme:{name}"),
            &name,
            true,
            checked,
            None::<&str>,
        )?;
        handles.themes_submenu.append(&item)?;
        items_guard.push((name, item));
    }

    handles
        .themes_submenu
        .append(&PredefinedMenuItem::separator(app)?)?;
    let open_dir = MenuItem::with_id(
        app,
        "themes_open_folder",
        "Open Themes Folder",
        true,
        None::<&str>,
    )?;
    let refresh = MenuItem::with_id(app, "themes_refresh", "Refresh Themes", true, None::<&str>)?;
    handles.themes_submenu.append(&open_dir)?;
    handles.themes_submenu.append(&refresh)?;
    Ok(())
}

pub fn refresh_recents_menu(
    app: &AppHandle,
    handles: &MenuHandles,
    recents: &[PathBuf],
) -> tauri::Result<()> {
    clear_submenu(&handles.recents_submenu)?;
    let mut paths_guard = handles
        .recent_paths
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    paths_guard.clear();

    if recents.is_empty() {
        let empty = MenuItem::with_id(app, "recent_empty", "(None)", false, None::<&str>)?;
        handles.recents_submenu.append(&empty)?;
        return Ok(());
    }

    for (index, path) in recents.iter().enumerate() {
        let label = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let item = MenuItem::with_id(app, format!("recent:{index}"), label, true, None::<&str>)?;
        handles.recents_submenu.append(&item)?;
        paths_guard.push(path.clone());
    }
    Ok(())
}

fn clear_submenu(submenu: &Submenu<Wry>) -> tauri::Result<()> {
    while let Some(item) = submenu.items()?.into_iter().next() {
        submenu.remove(&item)?;
    }
    Ok(())
}

pub fn handle_menu_event(app: &AppHandle, id: &str) {
    if let Some(theme_name) = id.strip_prefix("theme:") {
        select_theme(app, theme_name);
        return;
    }
    if let Some(index_str) = id.strip_prefix("recent:") {
        if let Ok(index) = index_str.parse::<usize>() {
            open_recent_index(app, index);
        }
        return;
    }

    match id {
        "file_new_window" => {
            let state = app.state::<AppState>();
            let focused = windows::focused_document_window(app);
            let label = match state.sessions.lock() {
                Ok(mut sessions) => {
                    let inherited_workspace = focused
                        .as_deref()
                        .and_then(|f| sessions.get(f))
                        .and_then(|s| s.workspace_root.clone());
                    let show_status_bar = state
                        .settings
                        .lock()
                        .map(|s| s.show_status_bar)
                        .unwrap_or(true);
                    let label = state.allocate_window_label(&sessions);
                    let mut session = crate::state::WindowSession::new(&label, show_status_bar);
                    session.workspace_root = inherited_workspace;
                    sessions.insert(label.clone(), session);
                    label
                }
                Err(_) => return,
            };
            if windows::create_document_window(app, &label).is_err()
                && let Ok(mut sessions) = state.sessions.lock()
            {
                sessions.remove(&label);
            }
            return;
        }
        "file_preferences" => {
            let _ = windows::open_preferences_window(app);
            return;
        }
        "help_about" => {
            let _ = windows::open_about_window(app);
            return;
        }
        "file_exit" => {
            windows::handle_exit_request(app);
            return;
        }
        "themes_refresh" => {
            let state = app.state::<AppState>();
            if let Some(registry) = app.try_state::<MenuRegistry>() {
                let themes = windows::list_theme_infos(state.inner()).unwrap_or_default();
                let active = state
                    .active_theme_name()
                    .unwrap_or_else(|_| "jotter-light".to_string());
                registry.refresh_themes_menu(app, &themes, &active);
            }
            return;
        }
        "themes_open_folder" => {
            let state = app.state::<AppState>();
            if let Ok(dir) = state.themes_dir.lock().map(|d| d.clone()) {
                let _ = std::fs::create_dir_all(&dir);
                #[cfg(target_os = "windows")]
                {
                    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                }
                #[cfg(target_os = "macos")]
                {
                    let _ = std::process::Command::new("open").arg(&dir).spawn();
                }
                #[cfg(all(unix, not(target_os = "macos")))]
                {
                    let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
                }
            }
            return;
        }
        _ => {}
    }

    let Some(target) = windows::focused_document_window(app) else {
        return;
    };

    match id {
        "file_new" => emit(app, &target, "menu:file:new", ()),
        "file_open" => emit(app, &target, "menu:file:open", ()),
        "file_open_folder" => emit(app, &target, "menu:file:open-folder", ()),
        "file_save" => emit(app, &target, "menu:file:save", ()),
        "file_save_as" => emit(app, &target, "menu:file:save-as", ()),
        "file_reload" => emit(app, &target, "menu:file:reload", ()),
        "export_html" => emit(
            app,
            &target,
            "menu:file:export",
            ExportMenuPayload {
                format: "html",
                styled: true,
            },
        ),
        "export_html_plain" => emit(
            app,
            &target,
            "menu:file:export",
            ExportMenuPayload {
                format: "html",
                styled: false,
            },
        ),
        "export_pdf" => emit(
            app,
            &target,
            "menu:file:export",
            ExportMenuPayload {
                format: "pdf",
                styled: true,
            },
        ),
        "export_png" => emit(
            app,
            &target,
            "menu:file:export",
            ExportMenuPayload {
                format: "png",
                styled: true,
            },
        ),
        "file_close" => {
            if let Some(window) = app.get_webview_window(&target) {
                let _ = window.close();
            }
        }
        "edit_undo" => emit(app, &target, "menu:edit:undo", ()),
        "edit_redo" => emit(app, &target, "menu:edit:redo", ()),
        "edit_find" => emit(app, &target, "menu:edit:find", ()),
        "edit_replace" => emit(app, &target, "menu:edit:replace", ()),
        "para_h1" => emit(app, &target, "menu:paragraph:heading", 1u8),
        "para_h2" => emit(app, &target, "menu:paragraph:heading", 2u8),
        "para_h3" => emit(app, &target, "menu:paragraph:heading", 3u8),
        "para_h4" => emit(app, &target, "menu:paragraph:heading", 4u8),
        "para_h5" => emit(app, &target, "menu:paragraph:heading", 5u8),
        "para_h6" => emit(app, &target, "menu:paragraph:heading", 6u8),
        "para_paragraph" => emit(app, &target, "menu:paragraph:paragraph", ()),
        "para_table" => emit(app, &target, "menu:paragraph:table", ()),
        "para_code_fence" => emit(app, &target, "menu:paragraph:code-fence", ()),
        "para_math_block" => emit(app, &target, "menu:paragraph:math-block", ()),
        "para_quote" => emit(app, &target, "menu:paragraph:quote", ()),
        "para_ordered_list" => emit(app, &target, "menu:paragraph:ordered-list", ()),
        "para_bullet_list" => emit(app, &target, "menu:paragraph:bullet-list", ()),
        "para_task_list" => emit(app, &target, "menu:paragraph:task-list", ()),
        "para_hr" => emit(app, &target, "menu:paragraph:hr", ()),
        "fmt_bold" => emit(app, &target, "menu:format:bold", ()),
        "fmt_italic" => emit(app, &target, "menu:format:italic", ()),
        "fmt_underline" => emit(app, &target, "menu:format:underline", ()),
        "fmt_code" => emit(app, &target, "menu:format:code", ()),
        "fmt_strike" => emit(app, &target, "menu:format:strikethrough", ()),
        "fmt_highlight" => emit(app, &target, "menu:format:highlight", ()),
        "fmt_superscript" => emit(app, &target, "menu:format:superscript", ()),
        "fmt_subscript" => emit(app, &target, "menu:format:subscript", ()),
        "fmt_link" => emit(app, &target, "menu:format:link", ()),
        "fmt_image" => emit(app, &target, "menu:format:image", ()),
        "fmt_inline_math" => emit(app, &target, "menu:format:inline-math", ()),
        "fmt_clear" => emit(app, &target, "menu:format:clear", ()),
        "view_sidebar" => toggle_flag(app, &target, "sidebar"),
        "view_source_mode" => toggle_flag(app, &target, "sourceMode"),
        "view_focus_mode" => toggle_flag(app, &target, "focusMode"),
        "view_typewriter_mode" => toggle_flag(app, &target, "typewriterMode"),
        "view_read_only" => toggle_flag(app, &target, "readOnly"),
        "view_status_bar" => toggle_flag(app, &target, "showStatusBar"),
        "view_devtools" => {
            #[cfg(debug_assertions)]
            if let Some(window) = app.get_webview_window(&target) {
                if window.is_devtools_open() {
                    window.close_devtools();
                } else {
                    window.open_devtools();
                }
            }
            #[cfg(not(debug_assertions))]
            let _ = target;
        }
        _ => {}
    }
}

fn emit<S: Serialize + Clone>(app: &AppHandle, target: &str, event: &str, payload: S) {
    let _ = app.emit_to(target, event, payload);
}

fn toggle_flag(app: &AppHandle, target: &str, flag: &'static str) {
    let state = app.state::<AppState>();
    let updated = {
        let Ok(mut sessions) = state.sessions.lock() else {
            return;
        };
        let Some(session) = sessions.get_mut(target) else {
            return;
        };
        let enabled = match flag {
            "sidebar" => {
                session.flags.sidebar = !session.flags.sidebar;
                session.flags.sidebar
            }
            "sourceMode" => {
                session.flags.source_mode = !session.flags.source_mode;
                session.flags.source_mode
            }
            "focusMode" => {
                session.flags.focus_mode = !session.flags.focus_mode;
                session.flags.focus_mode
            }
            "typewriterMode" => {
                session.flags.typewriter_mode = !session.flags.typewriter_mode;
                session.flags.typewriter_mode
            }
            "readOnly" => {
                session.flags.read_only = !session.flags.read_only;
                session.flags.read_only
            }
            "showStatusBar" => {
                session.flags.show_status_bar = !session.flags.show_status_bar;
                session.flags.show_status_bar
            }
            _ => return,
        };
        (session.flags, enabled)
    };
    if let Some(registry) = app.try_state::<MenuRegistry>() {
        registry.sync_view_checks(target, &updated.0);
    }
    emit(app, target, "window-flags-changed", updated.0);
    emit(
        app,
        target,
        "menu:view:toggle",
        ViewTogglePayload {
            flag,
            enabled: updated.1,
        },
    );
}

fn select_theme(app: &AppHandle, name: &str) {
    let state = app.state::<AppState>();
    if let Ok(mut settings) = lock(&state.settings) {
        let system_dark = lock(&state.system_dark).map(|d| *d).unwrap_or(false);
        let dark_slot = match settings.appearance {
            crate::settings::Appearance::Dark => true,
            crate::settings::Appearance::Light => false,
            crate::settings::Appearance::Auto => system_dark,
        };
        if dark_slot {
            settings.theme.dark = name.to_string();
        } else {
            settings.theme.light = name.to_string();
        }
    }
    let _ = state.persist_settings();
    windows::emit_theme_changed(app, state.inner());
}

fn open_recent_index(app: &AppHandle, index: usize) {
    let path = app
        .try_state::<MenuRegistry>()
        .and_then(|registry| registry.recent_path(index));
    let (Some(path), Some(target)) = (path, windows::focused_document_window(app)) else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        if let Ok(outcome) =
            commands::open_path_for_window(&app, state.inner(), &target, &path, true, false)
            && outcome.action == "loaded"
            && let Some(document) = outcome.document
        {
            emit(&app, &outcome.label, "document-opened", document);
        }
    });
}
