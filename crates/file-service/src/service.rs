use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use jotter_document_core::Document;
use serde::{Deserialize, Serialize};

use crate::error::FileError;
use crate::fs::{FileSystem, RealFileSystem};
use crate::recents::RecentFiles;
use crate::stamp::FileStamp;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Result of comparing the on-disk file to a previously read stamp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExternalChange {
    Unchanged,
    Modified { current: FileStamp },
    Deleted,
}

/// A document loaded from disk together with its external-change stamp.
#[derive(Debug, Clone)]
pub struct LoadedFile {
    pub path: PathBuf,
    pub document: Document,
    pub stamp: FileStamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: PathBuf,
    pub relative_path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub depth: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileTree {
    pub root: PathBuf,
    pub entries: Vec<FileEntry>,
    pub truncated: bool,
}

/// Scoped file access with atomic saves and conflict detection.
pub struct FileService {
    fs: Arc<dyn FileSystem>,
    roots: Vec<PathBuf>,
    recents: RecentFiles,
    recents_path: Option<PathBuf>,
    max_recents: usize,
}

impl FileService {
    pub fn new(fs: Arc<dyn FileSystem>, roots: Vec<PathBuf>, max_recents: usize) -> Self {
        let roots = roots
            .into_iter()
            .map(|root| fs.canonicalize(&root).unwrap_or(root))
            .collect();
        Self {
            fs,
            roots,
            recents: RecentFiles::default(),
            recents_path: None,
            max_recents,
        }
    }

    pub fn with_real_fs(roots: Vec<PathBuf>, max_recents: usize) -> Self {
        Self::new(Arc::new(RealFileSystem), roots, max_recents)
    }

    pub fn allowed_roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// Resolve an existing path after checking scope and sensitive-path policy.
    pub fn ensure_readable(&self, path: &Path) -> Result<PathBuf, FileError> {
        self.resolve_existing(path)
    }

    /// List a bounded, scoped Markdown file tree. Hidden and sensitive paths
    /// are skipped, and symlinks that resolve outside the allowlist are not
    /// followed.
    pub fn list_tree(&mut self, root: &Path) -> Result<FileTree, FileError> {
        const MAX_ENTRIES: usize = 2_000;
        const MAX_DEPTH: usize = 12;

        let root = self.resolve_existing(root)?;
        if !self
            .fs
            .metadata(&root)
            .map_err(|source| io_error(&root, source))?
            .is_dir
        {
            return Err(FileError::InvalidPath { path: root });
        }
        let mut entries = Vec::new();
        let mut truncated = false;
        self.walk_tree(
            &root,
            &root,
            0,
            MAX_DEPTH,
            MAX_ENTRIES,
            &mut entries,
            &mut truncated,
        )?;
        Ok(FileTree {
            root,
            entries,
            truncated,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn walk_tree(
        &mut self,
        root: &Path,
        directory: &Path,
        depth: usize,
        max_depth: usize,
        max_entries: usize,
        entries: &mut Vec<FileEntry>,
        truncated: &mut bool,
    ) -> Result<(), FileError> {
        if *truncated || depth > max_depth {
            return Ok(());
        }
        let mut children = match self.fs.read_dir(directory) {
            Ok(children) => children,
            Err(source) if directory == root => {
                return Err(io_error(directory, source));
            }
            Err(_) => return Ok(()),
        };
        children.sort_by_key(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
                .unwrap_or_default()
        });

        for child in children {
            if entries.len() >= max_entries {
                *truncated = true;
                break;
            }
            let name = child
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.starts_with('.') || is_sensitive(&child) {
                continue;
            }
            let Ok(canonical) = self.fs.canonicalize(&child) else {
                continue;
            };
            if self.ensure_allowed(&canonical).is_err()
                || self.ensure_not_sensitive(&canonical).is_err()
            {
                continue;
            }
            let metadata = match self.fs.metadata(&canonical) {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };
            let is_dir = metadata.is_dir;
            if !is_dir && !is_markdown_file(&canonical) {
                continue;
            }
            let Ok(relative_path) = canonical.strip_prefix(root) else {
                continue;
            };
            let relative_path = relative_path.to_path_buf();
            entries.push(FileEntry {
                path: canonical.clone(),
                relative_path,
                name,
                is_dir,
                depth,
            });
            if is_dir {
                self.walk_tree(
                    root,
                    &canonical,
                    depth + 1,
                    max_depth,
                    max_entries,
                    entries,
                    truncated,
                )?;
            }
        }
        Ok(())
    }

    /// Add a user-approved directory (for example the parent of a file chosen
    /// in a native open dialog) to the scoped allowlist.
    pub fn add_allowed_root(&mut self, root: PathBuf) {
        let canonical = self.fs.canonicalize(&root).unwrap_or(root);
        if !self.roots.iter().any(|existing| existing == &canonical) {
            self.roots.push(canonical);
        }
    }

    pub fn read(&mut self, path: &Path) -> Result<LoadedFile, FileError> {
        let path = self.resolve_existing(path)?;
        let bytes = self.fs.read(&path).map_err(|source| io_error(&path, source))?;
        let metadata = self
            .fs
            .metadata(&path)
            .map_err(|source| io_error(&path, source))?;
        let document = Document::from_bytes(&bytes).map_err(|_| FileError::MalformedUtf8 {
            path: path.clone(),
        })?;
        let stamp = FileStamp::from_bytes(&bytes, metadata);
        self.add_recent(&path);
        Ok(LoadedFile {
            path,
            document,
            stamp,
        })
    }

    /// Save only if the on-disk content still matches `expected`.
    pub fn save(
        &mut self,
        path: &Path,
        document: &Document,
        expected: &FileStamp,
    ) -> Result<FileStamp, FileError> {
        let target = self.resolve_write(path)?;
        match self.fs.metadata(&target) {
            Ok(metadata) => {
                let bytes = self
                    .fs
                    .read(&target)
                    .map_err(|source| io_error(&target, source))?;
                let current = FileStamp::from_bytes(&bytes, metadata);
                if !current.same_content(expected) {
                    return Err(FileError::Conflict {
                        path: target,
                        current,
                    });
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(FileError::Deleted { path: target });
            }
            Err(source) => return Err(io_error(&target, source)),
        }

        let bytes = document.to_bytes();
        self.write_atomic(&target, &bytes)?;
        let metadata = self
            .fs
            .metadata(&target)
            .map_err(|source| io_error(&target, source))?;
        let stamp = FileStamp::from_bytes(&bytes, metadata);
        self.add_recent(&target);
        Ok(stamp)
    }

    /// Write a new file (or replace an existing one) atomically.
    pub fn save_as(&mut self, path: &Path, document: &Document) -> Result<FileStamp, FileError> {
        let target = self.resolve_write(path)?;
        let bytes = document.to_bytes();
        self.write_atomic(&target, &bytes)?;
        let metadata = self
            .fs
            .metadata(&target)
            .map_err(|source| io_error(&target, source))?;
        let stamp = FileStamp::from_bytes(&bytes, metadata);
        self.add_recent(&target);
        Ok(stamp)
    }

    /// Create a new empty Markdown file inside `parent_dir` (refusing overwrites,
    /// traversal, sensitive names, or paths outside allowed roots).
    pub fn create_file(&mut self, parent_dir: &Path, raw_name: &str) -> Result<PathBuf, FileError> {
        let file_name = normalize_new_file_name(raw_name)?;
        let canonical_parent = self.resolve_existing_dir(parent_dir)?;
        let target = self.resolve_write(&canonical_parent.join(&file_name))?;
        if self.fs.metadata(&target).is_ok() {
            return Err(FileError::AlreadyExists { path: target });
        }
        self.write_atomic(&target, b"")?;
        let canonical = self
            .fs
            .canonicalize(&target)
            .unwrap_or_else(|_| target.clone());
        Ok(canonical)
    }

    /// Create a new subdirectory inside `parent_dir` (refusing existing entries,
    /// traversal, sensitive names, or paths outside allowed roots).
    pub fn create_dir(&mut self, parent_dir: &Path, raw_name: &str) -> Result<PathBuf, FileError> {
        let dir_name = validate_single_entry_name(raw_name)?;
        let canonical_parent = self.resolve_existing_dir(parent_dir)?;
        let target = self.resolve_write(&canonical_parent.join(&dir_name))?;
        if self.fs.metadata(&target).is_ok() {
            return Err(FileError::AlreadyExists { path: target });
        }
        self.fs
            .create_dir_all(&target)
            .map_err(|source| io_error(&target, source))?;
        let canonical = self
            .fs
            .canonicalize(&target)
            .unwrap_or_else(|_| target.clone());
        Ok(canonical)
    }

    /// Rename an existing file or folder within its parent directory.
    /// Refuses renaming allowed root directories, overwriting another entry,
    /// path traversal, or sensitive names.
    pub fn rename_path(&mut self, from: &Path, new_name: &str) -> Result<PathBuf, FileError> {
        let valid_name = validate_single_entry_name(new_name)?;
        let canonical_from = self.resolve_existing(from)?;
        if self.is_allowed_root(&canonical_from) {
            return Err(FileError::InvalidPath {
                path: canonical_from,
            });
        }
        let parent = canonical_from
            .parent()
            .ok_or_else(|| FileError::InvalidPath {
                path: canonical_from.clone(),
            })?;
        let target = self.resolve_write(&parent.join(&valid_name))?;
        if target == canonical_from {
            return Ok(canonical_from);
        }
        let case_only_same = cfg!(windows)
            && canonical_from
                .to_string_lossy()
                .eq_ignore_ascii_case(&target.to_string_lossy());
        if !case_only_same && self.fs.metadata(&target).is_ok() {
            return Err(FileError::AlreadyExists { path: target });
        }
        self.fs
            .rename(&canonical_from, &target)
            .map_err(|source| io_error(&target, source))?;
        let canonical_to = self
            .fs
            .canonicalize(&target)
            .unwrap_or_else(|_| target.clone());
        Ok(canonical_to)
    }

    /// Delete an existing file or folder inside the allowed roots.
    /// Refuses deleting any allowed root directory or sensitive path.
    pub fn delete_path(&mut self, path: &Path) -> Result<(), FileError> {
        let canonical = self.resolve_existing(path)?;
        if self.is_allowed_root(&canonical) {
            return Err(FileError::InvalidPath { path: canonical });
        }
        let metadata = self
            .fs
            .metadata(&canonical)
            .map_err(|source| io_error(&canonical, source))?;
        if metadata.is_dir {
            self.fs
                .remove_dir_all(&canonical)
                .map_err(|source| io_error(&canonical, source))
        } else {
            self.fs
                .remove(&canonical)
                .map_err(|source| io_error(&canonical, source))
        }
    }

    pub fn check_external(
        &self,
        path: &Path,
        expected: &FileStamp,
    ) -> Result<ExternalChange, FileError> {
        let path = match self.resolve_existing(path) {
            Ok(path) => path,
            Err(FileError::NotFound { .. }) => return Ok(ExternalChange::Deleted),
            Err(error) => return Err(error),
        };
        let metadata = match self.fs.metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(ExternalChange::Deleted);
            }
            Err(source) => return Err(io_error(&path, source)),
        };
        let bytes = match self.fs.read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(ExternalChange::Deleted);
            }
            Err(source) => return Err(io_error(&path, source)),
        };
        let current = FileStamp::from_bytes(&bytes, metadata);
        if current.same_content(expected) {
            Ok(ExternalChange::Unchanged)
        } else {
            Ok(ExternalChange::Modified { current })
        }
    }

    pub fn add_recent(&mut self, path: &Path) {
        self.recents.add(path, self.max_recents);
    }

    pub fn recent_files(&self) -> &[PathBuf] {
        self.recents.paths()
    }

    pub fn set_recents_path(&mut self, path: PathBuf) {
        self.recents_path = Some(path);
    }

    pub fn save_recents(&self) -> Result<(), FileError> {
        let Some(path) = &self.recents_path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            self.fs
                .create_dir_all(parent)
                .map_err(|source| io_error(parent, source))?;
        }
        let bytes = serde_json::to_vec_pretty(&self.recents).map_err(|error| FileError::Io {
            path: path.clone(),
            source: io::Error::new(io::ErrorKind::InvalidData, error),
        })?;
        self.fs
            .write(path, &bytes)
            .map_err(|source| io_error(path, source))
    }

    pub fn load_recents(&mut self) -> Result<(), FileError> {
        let Some(path) = self.recents_path.clone() else {
            return Ok(());
        };
        let bytes = match self.fs.read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.recents = RecentFiles::default();
                return Ok(());
            }
            Err(source) => return Err(io_error(&path, source)),
        };
        let recents: RecentFiles = serde_json::from_slice(&bytes).map_err(|error| {
            io_error(
                &path,
                io::Error::new(io::ErrorKind::InvalidData, error),
            )
        })?;
        self.recents = recents;
        self.recents.replace(self.recents.paths().to_vec(), self.max_recents);
        Ok(())
    }

    fn write_atomic(&self, target: &Path, bytes: &[u8]) -> Result<(), FileError> {
        let parent = target.parent().unwrap_or_else(|| Path::new("."));
        self.fs
            .create_dir_all(parent)
            .map_err(|source| io_error(parent, source))?;
        let file_name = target
            .file_name()
            .ok_or_else(|| FileError::InvalidPath {
                path: target.to_path_buf(),
            })?
            .to_string_lossy();
        let temp = parent.join(format!(
            ".{file_name}.jotter-tmp-{}-{}",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));

        let result = (|| -> Result<(), FileError> {
            self.fs
                .write(&temp, bytes)
                .map_err(|source| io_error(&temp, source))?;
            self.fs
                .sync(&temp)
                .map_err(|source| io_error(&temp, source))?;
            self.fs
                .rename(&temp, target)
                .map_err(|source| io_error(target, source))?;
            Ok(())
        })();

        if result.is_err() {
            let _ = self.fs.remove(&temp);
        }
        result
    }

    fn resolve_existing(&self, path: &Path) -> Result<PathBuf, FileError> {
        self.ensure_not_sensitive(path)?;
        let canonical = self.fs.canonicalize(path).map_err(|source| {
            if source.kind() == io::ErrorKind::NotFound {
                FileError::NotFound {
                    path: path.to_path_buf(),
                }
            } else {
                io_error(path, source)
            }
        })?;
        self.ensure_allowed(&canonical)?;
        self.ensure_not_sensitive(&canonical)?;
        Ok(canonical)
    }

    fn resolve_write(&self, path: &Path) -> Result<PathBuf, FileError> {
        self.ensure_not_sensitive(path)?;
        let file_name = path
            .file_name()
            .ok_or_else(|| FileError::InvalidPath {
                path: path.to_path_buf(),
            })?;
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let canonical_parent = self.fs.canonicalize(parent).map_err(|source| {
            if source.kind() == io::ErrorKind::NotFound {
                FileError::NotFound {
                    path: parent.to_path_buf(),
                }
            } else {
                io_error(parent, source)
            }
        })?;
        let target = canonical_parent.join(file_name);
        self.ensure_allowed(&target)?;
        self.ensure_not_sensitive(&target)?;

        if let Ok(existing) = self.fs.canonicalize(&target) {
            self.ensure_allowed(&existing)?;
            self.ensure_not_sensitive(&existing)?;
        }
        Ok(target)
    }

    fn resolve_existing_dir(&self, path: &Path) -> Result<PathBuf, FileError> {
        let canonical = self.resolve_existing(path)?;
        if !self
            .fs
            .metadata(&canonical)
            .map_err(|source| io_error(&canonical, source))?
            .is_dir
        {
            return Err(FileError::InvalidPath { path: canonical });
        }
        Ok(canonical)
    }

    fn is_allowed_root(&self, canonical: &Path) -> bool {
        self.roots.iter().any(|root| {
            if cfg!(windows) {
                canonical
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&root.to_string_lossy())
            } else {
                canonical == root
            }
        })
    }

    fn ensure_allowed(&self, path: &Path) -> Result<(), FileError> {
        if self
            .roots
            .iter()
            .any(|root| path_starts_with(path, root))
        {
            Ok(())
        } else {
            Err(FileError::OutsideAllowedRoots {
                path: path.to_path_buf(),
            })
        }
    }

    fn ensure_not_sensitive(&self, path: &Path) -> Result<(), FileError> {
        if is_sensitive(path) {
            Err(FileError::SensitivePath {
                path: path.to_path_buf(),
            })
        } else {
            Ok(())
        }
    }
}

fn validate_single_entry_name(raw: &str) -> Result<String, FileError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.starts_with('.')
        || trimmed.contains(['/', '\\', '\0'])
        || trimmed.contains(':')
    {
        return Err(FileError::InvalidPath {
            path: PathBuf::from(raw),
        });
    }
    if is_sensitive(Path::new(trimmed)) {
        return Err(FileError::SensitivePath {
            path: PathBuf::from(trimmed),
        });
    }
    Ok(trimmed.to_string())
}

fn normalize_new_file_name(raw: &str) -> Result<String, FileError> {
    let valid = validate_single_entry_name(raw)?;
    if Path::new(&valid).extension().is_none() {
        Ok(format!("{valid}.md"))
    } else {
        Ok(valid)
    }
}

fn io_error(path: &Path, source: io::Error) -> FileError {
    FileError::Io {
        path: path.to_path_buf(),
        source,
    }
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

fn is_markdown_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "md" | "markdown" | "mdown"
            )
        })
}

fn is_sensitive(path: &Path) -> bool {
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