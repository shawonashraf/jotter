# jotter

A clean-room Markdown editor with a Rust-owned native shell, document model,
file handling, settings, themes, and export orchestration. The reference goal
is Typora 1 behavior and unmodified Typora 1 CSS themes, not Typora 2's
`theme.toml` contract.

**Status: candidate implementation, not 1:1 parity.** No approved Typora 1
reference captures exist in this repository, so no feature is marked
`parity-tested`. See [docs/FEATURE_INVENTORY.md](docs/FEATURE_INVENTORY.md)
and [docs/CLEAN_ROOM.md](docs/CLEAN_ROOM.md).

## Architecture

- `crates/md` (`jotter-md`) — `comrak 0.59` Markdown parser/serializer with
  Typora 1 defaults, exact block spans, and a `wasm32-unknown-unknown` build
  consumed by the frontend.
- `crates/document-core` — byte-preserving Markdown source, exact block spans,
  nested blocks, and CRLF/BOM/Unicode-safe patches.
- `crates/file-service` — scoped file access, atomic saves, external-change
  detection, recent files, and workspace file tree listing.
- `crates/theme-service` — Typora 1 CSS discovery and cascade
  (basic → `<theme>.css` → `base.user.css` → `<theme>.user.css`) without
  rewriting theme bytes.
- `crates/ipc` — versioned, schema-validated messages, size limits, path
  allowlists, and duplicate-id suppression.
- `crates/export-service` — dedicated clean HTML, PDF, and PNG export service
  with `StaticSvgRenderer`; never serializes the live editing DOM. Supports
  themed/unstyled HTML, local data-URI embedding, remote blocking, active-content
  removal, and opt-in YAML export settings.
- `src/` — Tauri 2 / Wry multi-window native shell with per-window `MenuRegistry`
  attaching all 7 Typora 1 native OS menus (`File`, `Edit`, `Paragraph`,
  `Format`, `View`, `Themes`, `Help`) to each document window, unmodified
  `jotter-theme://` serving, window-scoped `jotter-asset://` serving, separate
  top-level `Preferences` and `About` dialog windows, and an isolated
  `export-render.html` rendering bridge.
- `frontend/` (built into `web/`) — Vite 8 + SolidJS + TypeScript +
  ProseMirror Typora 1 `#write` single-pane WYSIWYG editor, CodeMirror 5
  `#typora-source` mode, live MathJax 4 SVG (`$...$`, `$$...$$`, `ui/safe`),
  Mermaid and `flowchart.js` diagrams, and clean-room `jotter-light` /
  `jotter-dark` bundled defaults.

The GPUI + WebView2 arrangement is intentionally not used.

## Build and test

```powershell
pnpm --dir frontend test
pnpm --dir frontend wasm
pnpm --dir frontend build
cargo +stable clippy --workspace --all-targets --offline
cargo test --workspace --offline
cargo build -p jotter --offline

# End-to-end Playwright suite (optionally auditing external Typora 1 theme corpora)
$env:NO_PROXY="127.0.0.1,localhost"; $env:no_proxy="127.0.0.1,localhost"
$env:JOTTER_THEME_CORPUS_DIR="C:\path\to\staged-themes"
# Optional: set JOTTER_TYPORA_THEMES_DIR to a local Typora 1 themes directory to include built-in themes
$env:JOTTER_TYPORA_THEMES_DIR="C:\path\to\typora\resources\style\themes"
pnpm --dir frontend test:e2e

# Windows native host UIA gate (7 menus, Preferences/About, File -> New multi-window, clean exit)
powershell -ExecutionPolicy Bypass -File tests/host-native-uia.ps1
```

Set `JOTTER_THEMES_DIR` to a folder containing Typora 1 `.css` themes, or use
`File → Preferences... → Choose Themes Folder...`. Third-party and Typora
themes are loaded at runtime as unmodified bytes and are never bundled in this
repository.

## Evidence

- `docs/evidence/theme-corpus-report.json` — individual per-theme audit across
  12 themes at 1200×900 for DPR `1`, `1.5`, and `2` (zero CSS rewriting).
- `docs/TEST_EVIDENCE.md` — red/green logs index.
- `docs/CLEAN_ROOM.md` — legal constraints and required Shawon reviews.

## License

Apache-2.0. See `LICENSE`, `LICENSE-APACHE`, `NOTICE`, and `DEPENDENCIES.md`.
No Typora proprietary code, themes, fonts, or installers are included.
