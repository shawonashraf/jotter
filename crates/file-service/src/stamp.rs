use std::time::SystemTime;

use sha2::{Digest, Sha256};

use crate::fs::FileMetadata;

/// Content fingerprint used to detect external changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStamp {
    pub len: u64,
    pub modified: Option<SystemTime>,
    pub sha256: [u8; 32],
}

impl FileStamp {
    pub fn from_bytes(bytes: &[u8], metadata: FileMetadata) -> Self {
        Self {
            len: metadata.len,
            modified: metadata.modified,
            sha256: Self::hash_bytes(bytes),
        }
    }

    pub fn hash_bytes(bytes: &[u8]) -> [u8; 32] {
        let digest = Sha256::digest(bytes);
        let mut hash = [0u8; 32];
        hash.copy_from_slice(&digest);
        hash
    }

    pub fn same_content(&self, other: &Self) -> bool {
        self.len == other.len && self.sha256 == other.sha256
    }
}