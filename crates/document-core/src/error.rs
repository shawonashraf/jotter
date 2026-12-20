use thiserror::Error;

/// Errors produced by the document core.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DocumentError {
    #[error("malformed UTF-8 at byte {valid_up_to}")]
    MalformedUtf8 {
        valid_up_to: usize,
        error_len: Option<usize>,
    },

    #[error("patch is based on version {base} but the document is at {current}")]
    StaleVersion { base: u64, current: u64 },

    #[error("block range {start}+{delete} is outside the document ({len} blocks)")]
    OutOfRange {
        start: usize,
        delete: usize,
        len: usize,
    },

    #[error("invalid replacement Markdown: {0}")]
    InvalidReplacement(&'static str),
}
