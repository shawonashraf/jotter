use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::error::IpcError;
use crate::message::{IpcMessage, IpcRequest, IpcResponse, ResponseResult, PROTOCOL_VERSION};

pub const DEFAULT_MAX_MESSAGE_BYTES: usize = 1024 * 1024;

/// Validates and dispatches IPC messages exactly once per id.
#[derive(Debug, Clone)]
pub struct IpcRouter {
    allowed_roots: Vec<PathBuf>,
    max_bytes: usize,
    seen_ids: HashSet<u64>,
}

impl IpcRouter {
    pub fn new(allowed_roots: Vec<PathBuf>) -> Self {
        let allowed_roots = allowed_roots
            .into_iter()
            .map(|root| fs::canonicalize(&root).unwrap_or(root))
            .map(strip_verbatim_prefix)
            .collect();
        Self {
            allowed_roots,
            max_bytes: DEFAULT_MAX_MESSAGE_BYTES,
            seen_ids: HashSet::new(),
        }
    }

    pub fn with_limit(mut self, max_bytes: usize) -> Self {
        self.max_bytes = max_bytes;
        self
    }

    /// Add a user-approved directory to the IPC path allowlist.
    pub fn add_allowed_root(&mut self, root: PathBuf) {
        let canonical = fs::canonicalize(&root).unwrap_or(root);
        let canonical = strip_verbatim_prefix(canonical);
        if !self.allowed_roots.iter().any(|existing| existing == &canonical) {
            self.allowed_roots.push(canonical);
        }
    }

    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    pub fn handle_bytes(&mut self, bytes: &[u8]) -> Result<IpcResponse, IpcError> {
        if bytes.len() > self.max_bytes {
            return Err(IpcError::TooLarge {
                limit: self.max_bytes,
                actual: bytes.len(),
            });
        }
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|error| IpcError::MalformedJson {
                message: error.to_string(),
            })?;
        let message: IpcMessage =
            serde_json::from_value(value).map_err(|error| IpcError::InvalidSchema {
                message: error.to_string(),
            })?;
        self.handle(message)
    }

    pub fn handle(&mut self, message: IpcMessage) -> Result<IpcResponse, IpcError> {
        if message.v != PROTOCOL_VERSION {
            return Err(IpcError::UnsupportedVersion {
                version: message.v,
            });
        }
        self.validate_request(&message.request)?;
        if self.seen_ids.contains(&message.id) {
            return Err(IpcError::DuplicateId { id: message.id });
        }
        self.seen_ids.insert(message.id);

        let result = match message.request {
            IpcRequest::Ping {} => ResponseResult::Pong,
            _ => ResponseResult::Accepted,
        };
        Ok(IpcResponse {
            v: PROTOCOL_VERSION,
            id: message.id,
            result,
        })
    }

    fn validate_request(&self, request: &IpcRequest) -> Result<(), IpcError> {
        match request {
            IpcRequest::Ping {} => Ok(()),
            IpcRequest::OpenFile { path } => self.validate_path(path),
            IpcRequest::SaveFile { path, .. } => self.validate_path(path),
            IpcRequest::Export { path, .. } => self.validate_path(path),
            IpcRequest::SetTheme { name } => {
                if name.is_empty()
                    || name == "."
                    || name == ".."
                    || name.contains('/')
                    || name.contains('\\')
                    || name.contains('\0')
                {
                    Err(IpcError::InvalidThemeName {
                        name: name.clone(),
                    })
                } else {
                    Ok(())
                }
            }
        }
    }

    /// Validate a path against the current allowlist and sensitive-path rules.
    pub fn validate_path(&self, path: &Path) -> Result<(), IpcError> {
        let allowed = self
            .resolve_candidate(path)
            .is_some_and(|candidate| {
                self.allowed_roots
                    .iter()
                    .any(|root| path_starts_with(&candidate, root))
                    && !is_sensitive(&candidate)
            });
        if allowed {
            Ok(())
        } else {
            Err(IpcError::PathNotAllowed {
                path: path.to_path_buf(),
            })
        }
    }

    fn resolve_candidate(&self, path: &Path) -> Option<PathBuf> {
        if path.as_os_str().is_empty() {
            return None;
        }
        if path
            .components()
            .any(|component| matches!(component, Component::ParentDir))
        {
            return None;
        }

        let absolute = if path.is_absolute() {
            path.to_path_buf()
        } else {
            env::current_dir().ok()?.join(path)
        };

        let resolved = if let Ok(canonical) = fs::canonicalize(&absolute) {
            canonical
        } else {
            let parent = absolute.parent()?;
            let name = absolute.file_name()?;
            fs::canonicalize(parent).ok()?.join(name)
        };
        Some(strip_verbatim_prefix(resolved))
    }
}

fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\")
            && !rest.starts_with("UNC\\")
        {
            return PathBuf::from(rest);
        }
    }
    path
}

fn path_starts_with(path: &Path, root: &Path) -> bool {
    if cfg!(windows) {
        let path = path.to_string_lossy().to_lowercase();
        let root = root.to_string_lossy().to_lowercase();
        let root_trimmed = root.trim_end_matches(['\\', '/']);
        path == root
            || path.starts_with(&format!("{root_trimmed}\\"))
            || path.starts_with(&format!("{root_trimmed}/"))
    } else {
        path.starts_with(root)
    }
}

pub fn is_sensitive_path(path: &Path) -> bool {
    let components: Vec<String> = path
        .components()
        .map(|component| component.as_os_str().to_string_lossy().to_string())
        .collect();

    for (index, component) in components.iter().enumerate() {
        let lower = component.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            ".ssh"
                | ".gnupg"
                | ".aws"
                | ".kube"
                | ".docker"
                | ".password-store"
                | ".credentials"
                | ".netrc"
                | ".npmrc"
                | ".pypirc"
                | "credentials"
        ) {
            return true;
        }
        if lower == "gcloud"
            && index > 0
            && components[index - 1].eq_ignore_ascii_case(".config")
        {
            return true;
        }
        if lower.starts_with("id_rsa")
            || lower.starts_with("id_ed25519")
            || lower.starts_with("id_dsa")
            || lower.starts_with("id_ecdsa")
        {
            return true;
        }
    }
    false
}

fn is_sensitive(path: &Path) -> bool {
    is_sensitive_path(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn router_defaults_to_one_mib_limit() {
        let router = IpcRouter::new(Vec::new());
        assert_eq!(router.max_bytes(), DEFAULT_MAX_MESSAGE_BYTES);
        assert!(router.allowed_roots.is_empty());
    }
}