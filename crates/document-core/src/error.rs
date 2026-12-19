use thiserror::Error;

/// Errors produced by the document core.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DocumentError {
    #[error("malformed UTF-8 at byte {valid_up_to}")]
    MalformedUtf8 {
        valid_up_to: usize,
        error_len: Option<usize>,
    },

    #[error("block index {index} is out of bounds for {len} blocks")]
    BlockIndexOutOfBounds { index: usize, len: usize },

    #[error("invalid replacement Markdown: {0}")]
    InvalidReplacement(&'static str),
}