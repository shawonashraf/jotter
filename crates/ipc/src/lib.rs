//! Versioned messages, schema validation, size limits, path allowlists, and
//! structured error reporting.

mod error;
mod message;
mod router;

pub use error::IpcError;
pub use message::{
    ExportFormat, IpcMessage, IpcRequest, IpcResponse, ResponseResult, PROTOCOL_VERSION,
};
pub use router::{is_sensitive_path, IpcRouter, DEFAULT_MAX_MESSAGE_BYTES};