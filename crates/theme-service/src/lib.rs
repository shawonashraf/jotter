//! Typora 1 CSS theme discovery, original-byte loading, cascade order, and
//! explicit remote/local resource policy.
//!
//! Runtime CSS is never rewritten. The cascade matches Typora 1:
//! basic styles, current theme, `base.user.css`, then
//! `{current-theme}.user.css`.

mod css;
mod error;
mod service;

pub use error::ThemeError;
pub use service::{
    Appearance, BlockedResource, CssEntry, CssRole, ResourceReport, ResourceStatus, ThemeBundle,
    ThemeInfo, ThemeSelection, ThemeService,
};