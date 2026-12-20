//! Byte-preserving Markdown document core for jotter.
//!
//! Documents are stored as top-level blocks with the exact whitespace bytes
//! between them. Edits arrive as block-range [`Patch`]es; untouched blocks and
//! their separators keep their original bytes, and UTF-8 BOM / line-ending
//! conventions are preserved on save.
//!
//! Adapted from Marpora (`crates/core/src/document.rs`, commit
//! `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
//! licensed under the Apache License, Version 2.0.

mod document;
mod error;

pub use document::{Block, Bom, Document, LineEnding, Patch, RemotePatch};
pub use error::DocumentError;
