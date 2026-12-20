//! Markdown ⇄ ProseMirror JSON for Jotter.
//!
//! Compiled natively for `jotter-document-core` and to WASM for the editor, so both
//! sides agree on block boundaries and on how a document is parsed.
//!
//! Adapted from Marpora (`crates/md/src/lib.rs`, commit
//! `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
//! licensed under the Apache License, Version 2.0.

mod options;
mod parse;
pub mod pm;
mod serialize;
#[cfg(feature = "wasm")]
mod wasm;

pub use options::{Flavor, options};
pub use parse::{Parsed, block_spans, parse};
pub use serialize::{BLOCK_SEP, serialize_block, serialize_doc};
