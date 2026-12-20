# jotter

A Typora 1–compatible Markdown editor built with a Rust + Tauri 2 native shell,
a `comrak 0.59` document core (native + WASM), a single-pane ProseMirror
WYSIWYG editor with live MathJax 4 SVG rendering, and runtime loading of
unmodified Typora 1 `.css` themes.

## Prerequisites

- **Rust:** pinned in `rust-toolchain.toml` (`1.100.1` with `wasm32-unknown-unknown`)
- **`wasm-bindgen` CLI:** `0.2.129` (on `PATH` or via `WASM_BINDGEN_BIN`)
- **Node & pnpm:** Node 24+, pnpm 12+
- **Target OS:** Windows 11 x64 (WebView2; Edge/Chrome used by headless PDF/PNG export)

## Workspace layout

- `crates/md` (`jotter-md`) — `comrak 0.59` Markdown ⇄ ProseMirror JSON parser/serializer and exact top-level block byte spans (`rlib` + `wasm32-unknown-unknown` `cdylib`).
- `crates/document-core` — byte-preserving canonical `Document` (UTF-8 BOM, LF/CRLF/CR preservation, block-range `Patch` / `RemotePatch`).
- `crates/file-service` — scoped file I/O, atomic writes, external-change stamps, recents, and Markdown file tree traversal.
- `crates/theme-service` — Typora 1 CSS discovery, cascade ordering (`base.css` → `<theme>.css` → `base.user.css` → `<theme>.user.css`), and resource auditing without rewriting CSS bytes.
- `crates/ipc` — versioned IPC message validation, size limits, path allowlists, and sensitive-path filtering.
- `crates/export-service` — dedicated clean HTML, PDF, and PNG export pipeline with `StaticSvgRenderer`, local resource embedding, active-content sanitization, and opt-in YAML export settings.
- `src/` — Tauri 2 multi-window native shell (`HashMap<WindowLabel, WindowSession>`), per-window Win32 `MenuRegistry`, `jotter-theme://` and window-scoped `jotter-asset://` custom protocols, native Preferences/About windows, and `export-render.html` SVG bridge.
- `frontend/` (bundled into `web/`) — Vite 8 + SolidJS + TypeScript + ProseMirror `#write` WYSIWYG editor, CodeMirror 5 `#typora-source` mode, MathJax 4 SVG, Mermaid / `flowchart.js` diagrams, and clean-room `jotter-light` / `jotter-dark` defaults.

## Build and run

```powershell
# Install frontend dependencies
pnpm --dir frontend install

# Build Rust WASM bindings + frontend bundle into web/
pnpm --dir frontend wasm
pnpm --dir frontend build

# Build and run the desktop binary
cargo build -p jotter
.\target\debug\jotter.exe
.\target\debug\jotter.exe path\to\document.md
```

Runtime environment variables:
- `JOTTER_THEMES_DIR` — default folder for external Typora 1 `.css` themes (also configurable via `File → Preferences... → Choose Themes Folder...`).
- `WASM_BINDGEN_BIN` — explicit path to `wasm-bindgen` `0.2.129` if not on `PATH`.

## Tests and checks

```powershell
# Frontend unit tests & typecheck
pnpm --dir frontend test
pnpm --dir frontend typecheck

# Rust tests & clippy (use --offline if building from the local Cargo cache)
cargo test --workspace
cargo +stable clippy --workspace --all-targets

# Playwright E2E tests (set NO_PROXY if a shell HTTP proxy is configured)
$env:NO_PROXY="127.0.0.1,localhost"; $env:no_proxy="127.0.0.1,localhost"
pnpm --dir frontend test:e2e

# Optional: include external Typora 1 theme directories in the 12-theme E2E audit
$env:JOTTER_THEME_CORPUS_DIR="C:\path\to\staged-themes"
$env:JOTTER_TYPORA_THEMES_DIR="C:\path\to\typora\resources\style\themes"
pnpm --dir frontend test:e2e -- themes-corpus.spec.ts

# Windows native UIA host smoke test (menus, Preferences/About, multi-window, clean exit)
powershell -ExecutionPolicy Bypass -File tests/host-native-uia.ps1
```

## License

Apache-2.0. See `LICENSE`, `NOTICE`, and `DEPENDENCIES.md`.
