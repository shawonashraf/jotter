//! jotter application library: testable shell logic and native entry point
//! support.

mod app;
pub mod text;

pub use app::run;
pub use text::{document_from_editor_text, normalize_line_endings};