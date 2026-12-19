use std::io;
use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ThemeError {
    #[error("themes directory not found: {path}")]
    ThemesDirNotFound { path: PathBuf },

    #[error("theme not found: {name}")]
    ThemeNotFound { name: String },

    #[error("invalid theme name: {name}")]
    InvalidThemeName { name: String },

    #[error("theme CSS is not valid UTF-8: {path}")]
    InvalidCssUtf8 { path: PathBuf },

    #[error("I/O error on {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}