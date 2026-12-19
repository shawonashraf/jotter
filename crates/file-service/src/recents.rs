use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub(crate) struct RecentFiles {
    paths: Vec<PathBuf>,
}

impl RecentFiles {
    pub(crate) fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub(crate) fn add(&mut self, path: &Path, max: usize) {
        self.paths.retain(|existing| existing != path);
        self.paths.insert(0, path.to_path_buf());
        self.paths.truncate(max);
    }

    pub(crate) fn replace(&mut self, paths: Vec<PathBuf>, max: usize) {
        self.paths = paths;
        self.paths.truncate(max);
    }
}