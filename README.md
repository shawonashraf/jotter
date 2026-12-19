# jotter

A clean-room Markdown editor with a Rust-owned native shell, document model,
file handling, settings, themes, and export orchestration. The reference goal
is Typora 1 behavior and existing Typora 1 CSS themes, not Typora 2's
`theme.toml` contract.

**Status: candidate implementation, not 1:1 parity.** No approved Typora 1
reference captures exist in this repository, so no feature is marked
`parity-tested`. See `docs/FEATURE_INVENTORY.md` and `docs/PHASE_REPORTS.md`.

## Architecture

- `crates/document-core` — byte-preserving Markdown source, exact block spans,
  nested blocks, CRLF/BOM/Unicode-safe patches.
- `crates/file-service` — scoped file access, atomic saves, external-change
  detection, recent files.
- `crates/theme-service` — Typora 1 CSS discovery and cascade
  (basic → theme → `base.user.css` → `{theme}.user.css`) without rewriting
  theme bytes.
- `crates/ipc` — versioned, schema-validated messages, size limits, path
  allowlists, duplicate suppression.
- `crates/export-service` — dedicated clean HTML renderer; never serializes
  the live editing DOM. Themed/unstyled HTML, local resource embedding,
  remote blocking, active-content removal, YAML export settings opt-in.
- `src/` + `web/` — Tauri 2 / Wry native shell, OS menus, native dialogs,
  separate About/Preferences windows, source editor, and sandboxed preview.

The GPUI + WebView2 arrangement is intentionally not used.

## Build and test

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets
cargo build -p jotter
.\target\debug\jotter.exe
```

Set `JOTTER_THEMES_DIR` to a folder containing Typora 1 `.css` themes, or use
Preferences → Choose Themes Folder. Themes are loaded at runtime and are not
bundled.

## Evidence

- `docs/TEST_EVIDENCE.md` indexes red/green logs.
- `docs/PHASE1_HOST_GATE.md` records the open native-host gate.
- `docs/CLEAN_ROOM.md` records legal constraints and required Shawon reviews.

## License

MIT OR Apache-2.0. See `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`, and
`DEPENDENCIES.md`. No Typora proprietary code, themes, fonts, or installers
are included.