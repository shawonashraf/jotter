use std::io;
use std::path::PathBuf;

use thiserror::Error;

use crate::stamp::FileStamp;

#[derive(Debug, Error)]
pub enum FileError {
    #[error("path is outside the allowed roots: {path}")]
    OutsideAllowedRoots { path: PathBuf },

    #[error("sensitive path is not accessible: {path}")]
    SensitivePath { path: PathBuf },

    #[error("file not found: {path}")]
    NotFound { path: PathBuf },

    #[error("file was deleted externally: {path}")]
    Deleted { path: PathBuf },

    #[error("file changed externally: {path}")]
    Conflict { path: PathBuf, current: FileStamp },

    #[error("malformed UTF-8 in {path}")]
    MalformedUtf8 { path: PathBuf },

    #[error("file already exists: {path}")]
    AlreadyExists { path: PathBuf },

    #[error("invalid path: {path}")]
    InvalidPath { path: PathBuf },

    #[error("I/O error on {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}