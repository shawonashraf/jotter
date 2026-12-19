//! Byte-preserving Markdown document core for jotter.
//!
//! The canonical representation is the original UTF-8 source. Parsing records
//! exact byte spans; serialization of an untouched document returns the
//! original bytes. Editing replaces one block's span and reparses, so all
//! untouched bytes (including CRLF, BOM, unusual whitespace, and the final
//! newline state) are preserved.

mod block;
mod document;
mod error;
mod line;
mod parser;

pub use block::{Block, BlockKind};
pub use document::{Bom, Document, LineEnding};
pub use error::DocumentError;