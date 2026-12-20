# AGENTS.md

Instructions for coding agents working in `jotter`.

## Project Identity & Hard Constraints

- **Target:** Typora 1–compatible Markdown editor (single-pane WYSIWYG `#write` surface, unmodified Typora 1 `.css` themes, live MathJax 4 LaTeX rendering, multi-window native desktop flow). Not Typora 2's `theme.toml` contract.
- **Clean-room only:** Never read, inspect, decompile, or copy from Typora's proprietary binaries, ASAR archives, compiled JS/bytecode, string dumps, built-in themes, fonts, or personal user profiles. Use only public docs, synthetic fixtures, user-approved captures, and reviewed open-source code.
- **License (`Apache-2.0`):** Workspace-wide `Apache-2.0`. Preserve `LICENSE`, `LICENSE-APACHE`, `NOTICE` (crediting Mohammad Askari / Marpora per Apache-2.0 §4(d) for adapted modules), and `DEPENDENCIES.md`. Never bundle proprietary or unreviewed third-party themes/fonts.
- **UI invariants:**
  - Single-pane distraction-free `#write` WYSIWYG editor styled directly by the active theme (`#typora-sidebar` with `Files`/`Outline` tabs, `<content><div id="write"><div id="typora-source">`, `footer.ty-footer` with `<`, `</>`) and word count.
  - Never add a permanent top formatting toolbar or a split preview iframe.
  - Never use GPUI + WebView2 with GPUI overlays (failed Windows HWND z-order spike).

## Architecture & Invariants

1. **Single Markdown parser (`crates/md`):**
   - `comrak 0.59` compiled natively (`rlib`) and to `wasm32-unknown-unknown` (`cdylib` via `wasm` feature, `wasm-bindgen =0.2.129`).
   - `crates/md/src/pm.rs` `MARK_ORDER` (`["link","em","strong","strike","highlight","sup","sub","code"]`) and node types MUST stay in sync with `frontend/src/editor/schema.ts`.
   - Rebuild WASM (`pnpm --dir frontend wasm`) whenever `crates/md` changes.
2. **Byte-preserving canonical document (`crates/document-core`):**
   - Rust owns canonical file bytes. Untouched documents and untouched blocks must round-trip byte-identically (UTF-8 BOM, LF/CRLF/CR, trailing whitespace, reference link definitions, front matter, raw HTML, math).
   - Callers reloading from disk via `replace_all` must call `doc.mark_saved(doc.version())`.
3. **Unmodified Typora 1 CSS themes (`crates/theme-service`, `src/protocols.rs`, `frontend/src/chrome/theme.ts`):**
   - Never rewrite theme CSS bytes or `url(...)` paths at runtime.
   - Serve original theme CSS and relative assets via `http://jotter-theme.localhost/...` in exact Typora 1 cascade order: `base.css` → `#theme-css` → `#theme-base-user-css` → `#theme-user-css`.
   - Keep CodeMirror 5 for `#typora-source` and fenced code blocks so Typora 1 `.CodeMirror` / `.cm-*` theme selectors work unmodified.
4. **Protocol & security boundaries (`src/protocols.rs`, `crates/ipc`, `crates/export-service`):**
   - `jotter-asset://localhost/<window-label>/...` MUST verify `ctx.webview_label() == <window-label>` and scope access strictly to that window's open document/workspace directory.
   - Reject `..` traversal, percent-encoded escapes, symlink escapes, and sensitive paths (`.ssh`, `.gnupg`, `.aws`, `.kube`, `.docker`, `.netrc`, `credentials`, `id_rsa*`, etc.) across `file-service`, `protocols.rs`, and `export-service`.
   - `export_render_complete` must verify `window.label() == request_id`.
   - Remote `http://`/`https://` styles, fonts, images, and connections are allowed by default via WebView2 CSP (`tauri.conf.json`, controlled by `Settings.allow_remote` at startup while keeping `script-src` strictly local); when disabled, violations are logged via `securitypolicyviolation` → `report_blocked_resource`.
5. **Dedicated clean export (`crates/export-service`, `src/export_bridge.rs`, `frontend/src/export-render.ts`):**
   - Never print or serialize the live `#write` editing DOM.
   - Pre-render math and diagrams through the isolated `export-render.html` hidden WebView fed only raw TeX/diagram strings, sanitize all SVGs/HTML (no `<script>`, no `on*`, no entity-obfuscated `javascript:`/`vbscript:` URIs), and keep YAML front-matter export settings disabled by default.
6. **Multi-window Windows shell (`src/`):**
   - Keep per-window `MenuRegistry` (`window.set_menu(...)` on document windows only; dialogs menu-free) — never switch back to shared `app.set_menu(...)` because closing a dialog destroys the shared Win32 `HMENU`.
   - Always check `outcome?.action === "loaded"` in `frontend/src/main.tsx` before replacing the caller window's editor state.

## Toolchain & Windows Testing Notes

- **Toolchain:** `rust-toolchain.toml` pins `1.100.1` (`wasm32-unknown-unknown`). If `cargo-clippy` is absent on `1.100.1`, run `cargo +stable clippy --workspace --all-targets`.
- **Offline Cargo / pnpm:** If behind a TLS-intercepting proxy, pass `--offline` to `cargo` and `--prefer-offline` to `pnpm`.
- **Vite vendor plugin (`frontend/src/vendor-plugin.ts`):** Always normalize `/vendor/mathjax/` and `/vendor/@mathjax/` paths with POSIX forward slashes (`/`) so Windows builds serve JS/font chunks cleanly.
- **Playwright on Windows:**
  - Use `Control` (not `Meta`) shortcuts and wait for `selectionchange` after clicks/arrow keys before reading ProseMirror state.
  - Set `$env:NO_PROXY="127.0.0.1,localhost"; $env:no_proxy="127.0.0.1,localhost"` if an HTTP proxy is active so Playwright's `webServer` health check succeeds.
  - Verify zero lingering `jotter.exe`, browser, or port-1420 Vite processes after tests.
- **Windows UIA host gate:** `powershell -ExecutionPolicy Bypass -File tests/host-native-uia.ps1` requires an unlocked interactive desktop session.

## Verification Checklist Before Committing

```powershell
pnpm --dir frontend test
pnpm --dir frontend wasm
pnpm --dir frontend build
cargo +stable clippy --workspace --all-targets
cargo test --workspace
cargo build -p jotter
$env:NO_PROXY="127.0.0.1,localhost"; $env:no_proxy="127.0.0.1,localhost"; pnpm --dir frontend test:e2e
```

## Git Workflow

- Follow strict TDD (red → green → refactor) and Conventional Commits (`feat(...)`, `fix(...)`, `docs(...)`, `chore(...)`).
- Stage specific files by name; never commit secrets, personal files, or transient debug/PID logs.
- Never create/switch/merge/rebase branches, push, or run destructive git commands without explicit user instruction. Prompt before pushing.
