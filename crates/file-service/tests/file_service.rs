use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use jotter_document_core::{Document, Patch};
use jotter_file_service::{
    ExternalChange, FileError, FileMetadata, FileService, FileSystem, FileStamp, RealFileSystem,
};

fn fixture_bytes(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    fs::read(path).unwrap()
}

fn service(root: &Path) -> FileService {
    FileService::with_real_fs(vec![root.to_path_buf()], 10)
}

#[test]
fn read_returns_document_stamp_and_recent_entry() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("basic.md");
    fs::write(&path, fixture_bytes("basic.md")).unwrap();
    let mut service = service(temp.path());

    let loaded = service.read(&path).unwrap();

    assert_eq!(loaded.document.to_bytes(), fixture_bytes("basic.md"));
    assert_eq!(loaded.stamp.len, fixture_bytes("basic.md").len() as u64);
    assert_eq!(loaded.stamp.sha256, FileStamp::hash_bytes(&fixture_bytes("basic.md")));
    assert_eq!(service.recent_files(), std::slice::from_ref(&path));
}

#[test]
fn read_outside_allowed_root_is_rejected() {
    let temp = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let path = outside.path().join("secret.md");
    fs::write(&path, "secret").unwrap();
    let mut service = service(temp.path());

    let error = service.read(&path).unwrap_err();

    assert!(matches!(error, FileError::OutsideAllowedRoots { .. }));
}

#[test]
fn allowed_roots_can_be_extended_for_user_selected_files() {
    let temp = tempfile::tempdir().unwrap();
    let selected = tempfile::tempdir().unwrap();
    let path = selected.path().join("chosen.md");
    fs::write(&path, "chosen\n").unwrap();
    let mut service = service(temp.path());
    assert!(matches!(
        service.read(&path),
        Err(FileError::OutsideAllowedRoots { .. })
    ));

    service.add_allowed_root(selected.path().to_path_buf());
    let loaded = service.read(&path).unwrap();

    assert_eq!(loaded.document.as_str(), "chosen\n");
}

#[test]
fn sensitive_paths_are_rejected_even_inside_an_allowed_root() {
    let temp = tempfile::tempdir().unwrap();
    let ssh = temp.path().join(".ssh");
    fs::create_dir_all(&ssh).unwrap();
    let path = ssh.join("id_rsa");
    fs::write(&path, "private").unwrap();
    let mut service = service(temp.path());

    let error = service.read(&path).unwrap_err();

    assert!(matches!(error, FileError::SensitivePath { .. }));
}

#[test]
fn save_is_atomic_and_round_trips_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("doc.md");
    fs::write(&path, fixture_bytes("basic.md")).unwrap();
    let mut service = service(temp.path());
    let loaded = service.read(&path).unwrap();
    let mut document = loaded.document.clone();
    let paragraph = document
        .blocks()
        .iter()
        .position(|block| block.text.starts_with("A paragraph"))
        .unwrap();
    document
        .apply(&Patch {
            base_version: document.version(),
            start: paragraph,
            delete: 1,
            insert: vec!["Edited paragraph.".into()],
        })
        .unwrap();

    let new_stamp = service.save(&path, &document, &loaded.stamp).unwrap();

    assert_eq!(fs::read(&path).unwrap(), document.to_bytes());
    assert_eq!(new_stamp.sha256, FileStamp::hash_bytes(&document.to_bytes()));
    let leftovers: Vec<_> = fs::read_dir(temp.path())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains("jotter-tmp"))
        .collect();
    assert!(leftovers.is_empty(), "temporary files must be cleaned up");
}

#[test]
fn stale_save_returns_conflict_and_does_not_overwrite() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("doc.md");
    fs::write(&path, "original\n").unwrap();
    let mut service = service(temp.path());
    let loaded = service.read(&path).unwrap();
    fs::write(&path, "external edit\n").unwrap();
    let mut document = loaded.document.clone();
    document
        .apply(&Patch {
            base_version: document.version(),
            start: 0,
            delete: 1,
            insert: vec!["my edit".into()],
        })
        .unwrap();

    let error = service.save(&path, &document, &loaded.stamp).unwrap_err();

    assert!(matches!(error, FileError::Conflict { .. }));
    assert_eq!(fs::read_to_string(&path).unwrap(), "external edit\n");
}

#[test]
fn saving_after_external_delete_reports_deleted() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("doc.md");
    fs::write(&path, "original\n").unwrap();
    let mut service = service(temp.path());
    let loaded = service.read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    let mut document = loaded.document.clone();
    document
        .apply(&Patch {
            base_version: document.version(),
            start: 0,
            delete: 1,
            insert: vec!["my edit".into()],
        })
        .unwrap();

    let error = service.save(&path, &document, &loaded.stamp).unwrap_err();

    assert!(matches!(error, FileError::Deleted { .. }));
}

#[test]
fn external_change_check_distinguishes_unchanged_modified_and_deleted() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("doc.md");
    fs::write(&path, "one\n").unwrap();
    let mut service = service(temp.path());
    let loaded = service.read(&path).unwrap();

    assert_eq!(
        service.check_external(&path, &loaded.stamp).unwrap(),
        ExternalChange::Unchanged
    );

    fs::write(&path, "two\n").unwrap();
    assert!(matches!(
        service.check_external(&path, &loaded.stamp).unwrap(),
        ExternalChange::Modified { .. }
    ));

    fs::remove_file(&path).unwrap();
    assert_eq!(
        service.check_external(&path, &loaded.stamp).unwrap(),
        ExternalChange::Deleted
    );
}

struct FailingRenameFs {
    inner: RealFileSystem,
    fail: AtomicBool,
}

impl FileSystem for FailingRenameFs {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.inner.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.inner.write(path, bytes)
    }
    fn sync(&self, path: &Path) -> io::Result<()> {
        self.inner.sync(path)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(io::Error::other("injected rename failure"));
        }
        self.inner.rename(from, to)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        self.inner.remove(path)
    }
    fn metadata(&self, path: &Path) -> io::Result<FileMetadata> {
        self.inner.metadata(path)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.inner.canonicalize(path)
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.inner.create_dir_all(path)
    }
    fn read_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        self.inner.read_dir(path)
    }
}

#[test]
fn failed_atomic_save_preserves_the_previous_file() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("doc.md");
    fs::write(&path, "previous contents\n").unwrap();
    let fs_impl = Arc::new(FailingRenameFs {
        inner: RealFileSystem,
        fail: AtomicBool::new(true),
    });
    let mut service = FileService::new(fs_impl, vec![temp.path().to_path_buf()], 10);
    let loaded = service.read(&path).unwrap();
    let mut document = loaded.document.clone();
    document
        .apply(&Patch {
            base_version: document.version(),
            start: 0,
            delete: 1,
            insert: vec!["replacement".into()],
        })
        .unwrap();

    let result = service.save(&path, &document, &loaded.stamp);

    assert!(result.is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "previous contents\n");
    let leftovers: Vec<_> = fs::read_dir(temp.path())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains("jotter-tmp"))
        .collect();
    assert!(leftovers.is_empty(), "failed temp file must be removed");
}

#[test]
fn save_as_writes_a_new_file_and_updates_recents() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("new.md");
    let mut service = service(temp.path());
    let document = Document::from_utf8("# New\n");

    service.save_as(&path, &document).unwrap();

    assert_eq!(fs::read_to_string(&path).unwrap(), "# New\n");
    assert_eq!(service.recent_files(), &[path]);
}

#[test]
fn recents_deduplicate_cap_and_persist() {
    let temp = tempfile::tempdir().unwrap();
    let recents_path = temp.path().join("recents.json");
    let mut svc = service(temp.path());
    let a = temp.path().join("a.md");
    let b = temp.path().join("b.md");
    let c = temp.path().join("c.md");
    for path in [&a, &b, &c] {
        fs::write(path, "x\n").unwrap();
    }

    svc.add_recent(&a);
    svc.add_recent(&b);
    svc.add_recent(&a);
    assert_eq!(svc.recent_files(), &[a.clone(), b.clone()]);

    svc.set_recents_path(recents_path.clone());
    svc.save_recents().unwrap();
    let mut reloaded = service(temp.path());
    reloaded.set_recents_path(recents_path);
    reloaded.load_recents().unwrap();
    assert_eq!(reloaded.recent_files(), &[a.clone(), b.clone()]);

    let mut capped = FileService::with_real_fs(vec![temp.path().to_path_buf()], 2);
    capped.add_recent(&a);
    capped.add_recent(&b);
    capped.add_recent(&c);
    assert_eq!(capped.recent_files(), &[c, b]);
}

#[test]
fn metadata_and_stamp_are_exposed_for_external_checks() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("doc.md");
    fs::write(&path, "content\n").unwrap();
    let metadata = RealFileSystem.metadata(&path).unwrap();
    assert_eq!(metadata.len, 8);
    assert!(!metadata.is_dir);
    assert!(metadata.modified.is_some());
    let stamp = FileStamp::from_bytes(b"content\n", metadata);
    assert_eq!(stamp.len, 8);
    assert_eq!(stamp.sha256, FileStamp::hash_bytes(b"content\n"));
    let _: Option<SystemTime> = stamp.modified;
}

#[test]
fn file_tree_lists_markdown_files_and_skips_hidden_or_sensitive_paths() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("notes")).unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    fs::create_dir(root.join(".ssh")).unwrap();
    fs::write(root.join("root.md"), "# Root\n").unwrap();
    fs::write(root.join("notes/child.markdown"), "# Child\n").unwrap();
    fs::write(root.join("notes/ignore.txt"), "not markdown\n").unwrap();
    fs::write(root.join(".git/hidden.md"), "hidden\n").unwrap();
    fs::write(root.join(".ssh/id_rsa"), "secret\n").unwrap();
    let mut service = service(root);

    let tree = service.list_tree(root).unwrap();
    let names: Vec<&str> = tree
        .entries
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();

    assert!(names.contains(&"root.md"));
    assert!(names.contains(&"notes"));
    assert!(names.contains(&"child.markdown"));
    assert!(!names.contains(&"ignore.txt"));
    assert!(!names.contains(&".git"));
    assert!(!names.contains(&"hidden.md"));
    assert!(!names.contains(&".ssh"));
    assert!(!names.contains(&"id_rsa"));
    assert!(!tree.truncated);
    assert!(tree
        .entries
        .iter()
        .find(|entry| entry.name == "child.markdown")
        .unwrap()
        .relative_path
        .ends_with("notes/child.markdown"));
}

#[test]
fn file_tree_rejects_roots_outside_the_allowlist() {
    let allowed = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret.md"), "secret\n").unwrap();
    let mut service = service(allowed.path());

    let result = service.list_tree(outside.path());

    assert!(matches!(
        result,
        Err(FileError::OutsideAllowedRoots { .. })
    ));
}

struct SymlinkRedirectFs {
    inner: RealFileSystem,
    fail_canonicalize: PathBuf,
    redirect_from: PathBuf,
    redirect_to: PathBuf,
}

impl FileSystem for SymlinkRedirectFs {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.inner.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.inner.write(path, bytes)
    }
    fn sync(&self, path: &Path) -> io::Result<()> {
        self.inner.sync(path)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.inner.rename(from, to)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        self.inner.remove(path)
    }
    fn metadata(&self, path: &Path) -> io::Result<FileMetadata> {
        self.inner.metadata(path)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        if path == self.fail_canonicalize {
            return Err(io::Error::new(io::ErrorKind::NotFound, "broken symlink"));
        }
        if path == self.redirect_from {
            return self.inner.canonicalize(&self.redirect_to);
        }
        self.inner.canonicalize(path)
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.inner.create_dir_all(path)
    }
    fn read_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        self.inner.read_dir(path)
    }
}

#[test]
fn walk_tree_skips_uncanonicalizable_and_escaped_symlink_entries() {
    let root_a = tempfile::tempdir().unwrap();
    let root_b = tempfile::tempdir().unwrap();
    let ok_file = root_a.path().join("ok.md");
    let broken_link = root_a.path().join("broken.md");
    let escaped_link = root_a.path().join("escaped.md");
    let target_in_b = root_b.path().join("other.md");

    fs::write(&ok_file, "# OK\n").unwrap();
    fs::write(&broken_link, "# Broken\n").unwrap();
    fs::write(&escaped_link, "# Placeholder\n").unwrap();
    fs::write(&target_in_b, "# Other Root\n").unwrap();

    let canonical_root_a = RealFileSystem.canonicalize(root_a.path()).unwrap();
    let fs_impl = Arc::new(SymlinkRedirectFs {
        inner: RealFileSystem,
        fail_canonicalize: canonical_root_a.join("broken.md"),
        redirect_from: canonical_root_a.join("escaped.md"),
        redirect_to: target_in_b,
    });
    let mut svc = FileService::new(
        fs_impl,
        vec![root_a.path().to_path_buf(), root_b.path().to_path_buf()],
        10,
    );

    let tree = svc.list_tree(root_a.path()).unwrap();
    let names: Vec<&str> = tree.entries.iter().map(|e| e.name.as_str()).collect();

    assert_eq!(names, vec!["ok.md"]);
}

#[test]
fn create_rename_and_delete_file_and_folder_enforce_scope_and_safety() {
    let temp = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut svc = service(root);

    // Create file auto-appends `.md` when no extension is provided and refuses duplicates.
    let created = svc.create_file(root, "draft").unwrap();
    assert_eq!(created.file_name().unwrap(), "draft.md");
    assert!(created.is_file());
    assert!(matches!(
        svc.create_file(root, "draft.md"),
        Err(FileError::AlreadyExists { .. })
    ));

    // Reject traversal, hidden, sensitive, and out-of-root creations.
    assert!(matches!(
        svc.create_file(root, "../escape.md"),
        Err(FileError::InvalidPath { .. })
    ));
    assert!(matches!(
        svc.create_file(root, ".hidden.md"),
        Err(FileError::InvalidPath { .. })
    ));
    assert!(matches!(
        svc.create_file(root, "id_rsa"),
        Err(FileError::SensitivePath { .. })
    ));
    assert!(matches!(
        svc.create_file(outside.path(), "nope.md"),
        Err(FileError::OutsideAllowedRoots { .. })
    ));

    // Create folder, create nested file, rename file, and delete both.
    let folder = svc.create_dir(root, "chapter-1").unwrap();
    assert!(folder.is_dir());
    let nested = svc.create_file(&folder, "intro.md").unwrap();
    assert!(nested.is_file());

    let renamed = svc.rename_path(&nested, "overview.md").unwrap();
    assert_eq!(renamed.file_name().unwrap(), "overview.md");
    assert!(!nested.exists());
    assert!(renamed.is_file());

    // Refuses renaming or deleting the allowed root itself.
    assert!(matches!(
        svc.rename_path(root, "renamed-root"),
        Err(FileError::InvalidPath { .. })
    ));
    assert!(matches!(
        svc.delete_path(root),
        Err(FileError::InvalidPath { .. })
    ));

    // Refuses overwriting an existing file on rename.
    assert!(matches!(
        svc.rename_path(&created, "chapter-1"),
        Err(FileError::AlreadyExists { .. })
    ));

    svc.delete_path(&created).unwrap();
    assert!(!created.exists());
    svc.delete_path(&folder).unwrap();
    assert!(!folder.exists());
}
