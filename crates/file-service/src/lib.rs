//! Scoped file access, atomic saves, external-change detection, and recents.
//!
//! The service never silently overwrites an externally modified or deleted
//! file. Saves write a temporary file in the destination directory, sync it,
//! and rename it over the target; a failure leaves the previous file intact.

mod error;
mod fs;
mod recents;
mod service;
mod stamp;

pub use error::FileError;
pub use fs::{FileMetadata, FileSystem, RealFileSystem};
pub use service::{ExternalChange, FileEntry, FileService, FileTree, LoadedFile};
pub use stamp::FileStamp;