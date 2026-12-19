use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum IpcError {
    #[error("IPC message exceeds {limit} bytes (got {actual})")]
    TooLarge { limit: usize, actual: usize },

    #[error("malformed IPC JSON: {message}")]
    MalformedJson { message: String },

    #[error("invalid IPC schema: {message}")]
    InvalidSchema { message: String },

    #[error("unsupported IPC protocol version {version}")]
    UnsupportedVersion { version: u8 },

    #[error("duplicate IPC message id {id}")]
    DuplicateId { id: u64 },

    #[error("path is not allowed: {path}")]
    PathNotAllowed { path: PathBuf },

    #[error("invalid theme name: {name}")]
    InvalidThemeName { name: String },
}

impl IpcError {
    /// Stable machine-readable code for logs and UI error reporting.
    pub fn code(&self) -> &'static str {
        match self {
            IpcError::TooLarge { .. } => "too_large",
            IpcError::MalformedJson { .. } => "malformed_json",
            IpcError::InvalidSchema { .. } => "invalid_schema",
            IpcError::UnsupportedVersion { .. } => "unsupported_version",
            IpcError::DuplicateId { .. } => "duplicate_id",
            IpcError::PathNotAllowed { .. } => "path_not_allowed",
            IpcError::InvalidThemeName { .. } => "invalid_theme_name",
        }
    }
}