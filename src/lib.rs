//! jotter application library: multi-window Tauri 2 shell, custom protocols,
//! native menus, settings, and export rendering bridge.

pub mod app;
pub mod commands;
pub mod export_bridge;
pub mod menu;
pub mod protocols;
pub mod settings;
pub mod state;
pub mod text;
pub mod windows;

pub use app::run;
pub use text::{document_from_editor_text, normalize_line_endings};
