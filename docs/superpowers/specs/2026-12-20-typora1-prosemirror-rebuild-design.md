# Jotter — Typora 1–Compatible Rust Editor Rebuild Design

Date: 2026-12-20
Status: Approved by Shawon (2026-12-20)
Target platform: Windows 11 x64 first (macOS and Linux follow after Windows host gate)
Reference target: Typora 1.14.18 editing behavior and unmodified Typora 1 `.css` themes (not Typora 2's `theme.toml` contract)

---

## 1. Intent and Why

Jotter is a clean-room desktop Markdown editor with a Rust-owned native shell, document core, file I/O, theme loader, IPC boundary, and export pipeline. The goal is to preserve the calm, single-pane, WYSIWYG Typora 1 writing experience — including live MathJax/LaTeX rendering and drop-in runtime loading of existing Typora 1 `.css` themes without rewriting theme CSS.

An earlier local-model implementation produced an unusable UI and broken Markdown parser:
- **UI regression:** It built a dark split-pane app with a dense top button toolbar, a line-numbered CodeMirror text editor on the left, and a read-only `<iframe id="preview">` on the right. That contradicted Typora's single-pane `#write` WYSIWYG design and meant Typora 1 CSS themes did not style the editor at all.
- **Parser regression:** Despite listing `comrak` in `Cargo.toml`, `crates/document-core` bypassed `comrak` and hand-rolled ~1,600 lines of ad-hoc block and inline byte scanning, breaking CommonMark/GFM fidelity.

This rebuild replaces the editor frontend and Markdown/document core from the ground up using the spike-validated architecture, while keeping Jotter's clean Rust backend crates (`file-service`, `theme-service`, `ipc`, and the clean-export structure of `export-service`).

---

## 2. Goals, Non-Goals, and Anti-Goals

### Goals
1. **Exact Typora 1 visual chrome and single-pane WYSIWYG UX** matching Shawon's Windows Typora 1 reference screenshot:
   - Native Windows titlebar and OS menu bar: `File`, `Edit`, `Paragraph`, `Format`, `View`, `Themes`, `Help`.
   - Collapsible themed left sidebar (`#typora-sidebar`) with `Files` and `Outline` tabs.
   - Clean, distraction-free single-pane writing surface (`#write`) styled directly by the active Typora 1 `.css` theme.
   - Minimal bottom footer (`footer.ty-footer`): `<` (toggle sidebar) and `</>` (toggle Source Mode) on the bottom-left; `0 Words` (word/character count trigger) on the bottom-right.
   - Seamless in-place toggle between WYSIWYG (`#write`) and Source Mode (`#typora-source`).
2. **Real CommonMark/GFM + Typora-extension parsing (`comrak 0.59`) with byte-preserving round trips:**
   - Untouched documents are byte-identical on save.
   - Editing one block rewrites only that block's bytes; untouched blocks keep original whitespace, CRLF/LF, BOM, reference link definitions, setext headings, and indentation.
3. **Full Typora-style MathJax 4 & LaTeX rendering:**
   - Inline math (`$...$`) and display math (`$$...$$` and `` ```math `` fences) rendered live via MathJax 4 SVG output with Typora-compatible TeX macros, `ui/safe`, and configurable auto-numbering.
   - Clicking or cursoring into a formula reveals its TeX source with live SVG preview, collapsing seamlessly back to rendered SVG when the caret leaves.
4. **Unmodified Typora 1 `.css` theme compatibility at runtime:**
   - Exact cascade order: base styles → active theme → `base.user.css` → `{theme}.user.css`.
   - Original theme CSS bytes and relative `url(...)` / `@import` paths are preserved without string rewriting, served via a scoped Rust URI scheme protocol.
   - Remote fonts/images are blocked by default with an explicit Preferences toggle and per-request logging.
5. **Dedicated clean export pipeline:**
   - Standalone themed HTML, HTML without styles, PDF, and PNG image export built from a dedicated clean export document — never printing the live editing DOM.
   - Exported math renders cleanly as SVG; YAML export settings are disabled by default behind an explicit opt-in preference.

### Non-Goals (First Rebuild Milestone)
- Typora 2 `theme.toml` / `.md-*`-only theme contract.
- AI chat, LLM agents, MCP servers, or Marp slide presentation features (explicitly stripped if adapting from `marpora`).
- macOS and Linux packaging/verification before the Windows 11 host gate passes.
- Pandoc formats (Word, RTF, LaTeX, etc.) — remain isolated behind a later feature flag.
- Claiming "1:1 parity" without approved Typora 1 reference captures and passing differential tests.

### Anti-Goals (Failure Conditions Even If Code Compiles)
- Any split-pane preview layout, permanent top formatting button bar, or line-numbered raw editor in WYSIWYG mode.
- Rewriting user theme CSS bytes to make theme tests pass.
- Printing the live editor DOM (leaking carets, editing overlays, or Markdown markers into PDF/HTML exports).
- Using GPUI + WebView2 with GPUI-drawn overlays (failed Spike 001 on Windows due to HWND z-order).
- Inspecting, decompiling, or copying Typora's proprietary binaries, compiled JS/bytecode, string dumps, built-in themes, fonts, or installers.

---

## 3. Non-Negotiable Constraints

1. **Clean-room implementation only:** Never read, decompile, or copy from Typora's proprietary binaries, ASAR, bytecode (`atom.compiled.dist.jsc`), string dumps (`atom.strings.txt`), built-in themes, or user personal profiles. Use only public docs, synthetic fixtures, user-approved manual captures, and reviewed open-source code.
2. **Open-source license compliance (Workspace-wide Apache-2.0):** Relicense the entire workspace to `Apache-2.0` (replacing `MIT OR Apache-2.0`, removing `LICENSE-MIT`, keeping `LICENSE-APACHE`/`LICENSE`). When importing/adapting reviewed modules from `marpora` (Apache-2.0, commit `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), preserve `LICENSE` and update `NOTICE` to credit Mohammad Askari and the Marpora project per Apache-2.0 §4(d), and document every adapted module in `DEPENDENCIES.md`.
3. **Pinned Windows toolchain:** Pin `rust-toolchain.toml` to `1.100.1` with target `wasm32-unknown-unknown` (matching the locally installed toolchain and `wasm-bindgen 0.2.129`), without mutating the machine's global default toolchain.
4. **Strict TDD & evidence discipline:** Write failing behavioral tests first, preserve failing/passing evidence, never weaken tests to hide regressions, and track features honestly (`unimplemented`, `candidate-only`, `reference-captured`, `parity-tested`).
5. **Security defaults:** Validate IPC payloads and sizes; restrict file/asset access to approved document and theme directories; block sensitive directories (`.ssh`, `.gnupg`, `.aws`, `.kube`, credentials); block remote network fetches by default; strip active `<script>`/event handlers in standalone HTML export; disable YAML front-matter export overrides by default.
6. **Clean process exit:** Every test and app exit must leave zero orphaned WebView2, browser, Vite, or helper processes.
7. **Git discipline:** Commit scoped logical milestones with Conventional Commits; never run destructive git commands or push without Shawon's explicit confirmation.

---

## 4. Approaches Considered

| Approach | Summary | Tradeoffs | Decision |
|---|---|---|---|
| **A. Tauri 2 + Rust `comrak` core (native & WASM) + ProseMirror Typora 1 DOM + MathJax 4, adapting reviewed Apache-2.0 modules from `marpora`** | Tauri 2 provides native Windows menus, file dialogs, and separate Preferences/About windows. WebView2 runs a single-pane SolidJS + ProseMirror Typora 1 compatibility DOM (`#typora-sidebar`, `#write`, `#typora-source`, `footer.ty-footer`), CodeMirror 5 source mode, and MathJax 4 SVG. Rust `comrak 0.59` compiles natively and to WASM. Reuses Jotter's backend crates (`file-service`, `theme-service`, `ipc`, `export-service`) and adapts reviewed `marpora` markdown/editor modules (zero AI/Marp bloat). | Fastest path to real Typora 1 UX, unmodified CSS theming across sidebar/canvas/footer, and solid CommonMark/GFM + MathJax rendering; avoids Windows GPUI/WebView2 HWND overlay failures. Carries Apache-2.0 `NOTICE` attribution for adapted `marpora` code and uses TypeScript for the ProseMirror view layer. | **Picked by Shawon** |
| **B. Same Tauri 2 + `comrak` + ProseMirror + MathJax 4 stack, written 100% fresh** | Identical architecture to A, writing the `comrak`↔ProseMirror bridge, Typora DOM node views, inline reveal, tables, and MathJax views from scratch without importing `marpora` modules. | Single-author codebase with no third-party editor attribution, but significantly higher schedule and edge-case risk across IME, tables, inline reveal, and math editing. | Rejected |
| **C. GPUI outer shell + non-overlapping WebView2 editor pane** | GPUI draws outer window/sidebar/footer; WebView2 runs only the right-hand editor rect; dialogs use native OS windows. | Uses GPUI for chrome, but Typora 1 `.css` themes cannot style GPUI's sidebar/footer (breaking cohesive themed chrome like the dark sidebar in Shawon's screenshot) and re-opens the Phase 1 host gate. | Rejected |
| **Pure GPUI (no WebView)** | 100% Rust GPU-rendered editor without WebView2. | Ruled out: cannot load unmodified Typora 1 `.css` themes or run MathJax without writing a browser CSS engine and TeX layout engine from scratch. | Ruled out |

---

## 5. System Architecture

```text
+-------------------------------------------------------------------+
|  Rust Native Shell (src/, Tauri 2 / Wry)                          |
|  - Native Windows titlebar & OS Menu Bar                          |
|    (File | Edit | Paragraph | Format | View | Themes | Help)      |
|  - Native file/folder/save/export dialogs (rfd)                   |
|  - Separate native top-level windows: Preferences, About          |
|  - Custom scoped URI protocols:                                   |
|      jotter-theme://localhost/... (unmodified Typora 1 CSS/assets)|
|      jotter-asset://localhost/... (scoped document local images)  |
|  - File watcher & external-change notifications                   |
+---------------------------------+---------------------------------+
                                  | Schema-validated IPC (crates/ipc)
                                  v
+-------------------------------------------------------------------+
|  Rust Core & Services Workspace                                   |
|  - crates/md (jotter-md): comrak 0.59 <-> ProseMirror JSON +      |
|    exact top-level block byte spans (native rlib + WASM cdylib)   |
|  - crates/document-core: byte-preserving canonical Document       |
|    (BOM, CRLF/LF, Vec<Block {text, sep}>, Patch / RemotePatch)    |
|  - crates/file-service: scoped I/O, atomic writes, external       |
|    stamps, recents, bounded Markdown file tree                    |
|  - crates/theme-service: Typora 1 theme discovery, original-byte  |
|    cascade order, light/dark/auto, resource audit & remote policy |
|  - crates/export-service: clean dedicated HTML / PDF / PNG export |
|    (never live DOM), MathJax SVG, resource embedding, YAML opt-in |
+---------------------------------+---------------------------------+
                                  | Initial doc + block Patches
                                  v
+-------------------------------------------------------------------+
|  Browser Editing Layer (frontend/, Vite + SolidJS + TypeScript)   |
|  - jotter-md WASM: instant local Markdown <-> ProseMirror sync    |
|  - Typora 1 Compatibility DOM:                                    |
|      #typora-sidebar (Files | Outline)                            |
|      <content>                                                    |
|        <div id="write"> (ProseMirror WYSIWYG editor)              |
|        <div id="typora-source"> (CodeMirror 5 source mode)        |
|      </content>                                                   |
|      <footer class="ty-footer"> (<, </>, 0 Words)                 |
|  - MathJax 4 SVG (inline $...$, display $$...$$, live preview)    |
|  - Diagrams: Mermaid + flowchart.js (live render + click-to-edit) |
|  - In-page overlays: Find/Replace, Table dialog, Outline/Word     |
|    popovers, Quick Open, context menu                             |
+-------------------------------------------------------------------+
```

### 5.1 Workspace Cleanup, Git Disposition, & Module Boundaries

**Uncommitted working-tree disposition (approved by Shawon):** Retain the useful uncommitted backend work already in the working tree (`crates/export-service/src/render.rs`, `src/settings.rs`, `crates/file-service` file-tree support, `tests/host-native-uia.ps1`, and clean backend unit tests), and remove the broken code (`frontend/`, `web/`, `crates/editor-core/`, and the hand-rolled `crates/document-core` parser) plus transient test/PID logs (`frontend/test-results/`, `docs/evidence/*-pid.txt`, stale debug logs). Add transient artifact patterns to `.gitignore`.

| Current Path | Action | Reason |
|---|---|---|
| `Cargo.toml`, `LICENSE`, `NOTICE` | **Update to `Apache-2.0`** | Workspace-wide `Apache-2.0` license; remove `LICENSE-MIT`; credit Mohammad Askari / Marpora in `NOTICE`; pin `rust-toolchain.toml` to `1.100.1` + `wasm32-unknown-unknown`. |
| `crates/md` (new) | **Create** (adapted from reviewed `marpora/crates/md`, Apache-2.0) | Single `comrak 0.59` Markdown ⇄ ProseMirror JSON parser/serializer for both native Rust and WASM. |
| `crates/document-core` | **Rewrite** on top of `jotter-md` | Replace hand-rolled 1,600-line scanner with exact top-level block list (`Block { text, sep }`), BOM/CRLF/UTF-8 preservation, and versioned `Patch` / `RemotePatch`. |
| `crates/editor-core` | **Delete** | Only existed to compute raw text offsets for the broken CodeMirror fake-WYSIWYG editor. |
| `crates/file-service` | **Keep & refine** (preserving uncommitted file-tree work) | Already provides scoped I/O, atomic writes, external stamps, recents, and bounded Markdown file tree. Wire per-window file watchers and new `Document`. |
| `crates/theme-service` | **Keep & refine** | Already provides Typora 1 discovery, cascade order, light/dark/auto, and resource auditing. Wire directly into `jotter-theme://` protocol so original CSS bytes are served unmodified. |
| `crates/ipc` | **Keep & align** | Retain schema/size/path validation and sensitive-path exclusions; align message schemas with window-scoped `Patch` commands. |
| `crates/export-service` | **Keep & upgrade** (preserving uncommitted `render.rs` PDF/PNG pipeline) | Upgrade from `comrak 0.31` + old `document-core` to `comrak 0.59` + `jotter-md` / `jotter-document-core`; add injected static SVG rendering for MathJax 4 math and Mermaid/flowchart.js diagrams; keep active-content stripping, local embedding, remote blocking, and YAML opt-in. |
| `src/` | **Refactor** (preserving uncommitted `src/settings.rs`) | Multi-window Typora 1 native shell (`HashMap<WindowLabel, WindowSession>`), full native menu bar (`File`, `Edit`, `Paragraph`, `Format`, `View`, `Themes`, `Help`), `jotter-theme://` & window-scoped `jotter-asset://` protocols, Preferences/About windows, and clean export orchestration. |
| `frontend/` & `web/` | **Delete & rebuild** | Replace split-pane CodeMirror/iframe UI with SolidJS + TypeScript + ProseMirror + CodeMirror 5 + MathJax 4 + Mermaid/flowchart.js Typora 1 compatibility DOM. Production build outputs to `web/` (referenced by `tauri.conf.json`). |
| `docs/evidence/` & `frontend/test-results/` | **Clean & `.gitignore` policy** | Remove stale PID/debug artifacts; add `frontend/test-results/` and `docs/evidence/*-pid.txt` to `.gitignore`; keep curated milestone logs cleanly separated. |

### 5.2 UI & Chrome Specification (Grounded in Shawon's Reference Screenshot)

```text
+-----------------------------------------------------------------------+
| [T] jotter — document.md                                  [ - ][口][X] |  <- Native Windows titlebar
| File   Edit   Paragraph   Format   View   Themes   Help               |  <- Native OS menu bar
+-------------------+---------------------------------------------------+
|   Files   Outline |                                                   |
|   -----           |                                                   |
|  [file tree /     |                  #write                           |
|   outline items]  |     Single-pane WYSIWYG ProseMirror canvas        |
|                   |     styled directly by active Typora 1 CSS        |
|                   |     (inline reveal, live MathJax 4 SVG, tables,   |
|                   |      fenced code blocks, diagrams, images)        |
|                   |                                                   |
|                   |     (In Source Mode: #typora-source CodeMirror 5  |
|                   |      replaces #write in-place)                    |
+-------------------+---------------------------------------------------+
|  <   </>                                                      0 Words |  <- footer.ty-footer
+-----------------------------------------------------------------------+
```

- **No permanent top formatting toolbar.** Formatting actions live in the native `Paragraph` / `Format` menus, standard Typora keyboard shortcuts (`Ctrl+B`, `Ctrl+I`, `Ctrl+E`, `Ctrl+1..6`, `Ctrl+K`, `Ctrl+Shift+M`, etc.), Markdown auto-formatting input rules (`# `, `> `, `- `, `1. `, `- [ ] `, `` ``` ``, `$$`, `**text**`, `$x$`), and right-click context menus.
- **No split preview pane.** What you edit in `#write` IS the rendered document.
- **Sidebar (`#typora-sidebar`):** Collapsible via footer `<` button, `View → Toggle Sidebar`, or `Ctrl+Shift+L`. Top header switches between **Files** (folder file tree + recent files / open folder) and **Outline** (live clickable heading tree). Styled entirely by Typora 1 CSS variables/selectors (`--side-bar-bg-color`, `#typora-sidebar`, `.sidebar-tab`, `.outline-item`, `.file-tree-node`, etc.).
- **Footer (`footer.ty-footer`):** Minimal bottom bar with sidebar collapse icon (`<`), Source Mode toggle (`</>`), and `0 Words` button (opens word/character/line/reading-time popover). Hideable via `View → Status Bar`.
- **Default clean-room themes:** Ship two clean-room default themes (`jotter-light.css` and `jotter-dark.css`, adapted from Apache-2.0 Marpora default themes with no proprietary Typora assets) so first launch looks polished out-of-the-box, while user-installed Typora 1 `.css` themes are discovered from the user's configured Themes folder (and optionally auto-detected from `%APPDATA%\Typora\themes` only when the user enables/selects that folder in Preferences — never bundled).

### 5.3 Markdown & Document Core Design (`crates/md` + `crates/document-core`)

- **Parser/serializer (`crates/md`):**
  - Uses `comrak 0.59` with configurable Typora-compatible flavor options (GFM tables, strikethrough, tasklists, autolinks, footnotes, front matter delimiter `---`, math dollars `$` and `$$`, superscript, subscript, underline/highlight/alerts as configured, raw HTML, shortcodes).
  - Produces a ProseMirror `doc` JSON tree plus `blocks: Vec<Range<usize>>` mapping every top-level ProseMirror child node to its exact UTF-8 byte span in the source.
  - Source constructs that `comrak` consumes without emitting a visible AST node (e.g., link reference definitions `[id]: url`) or unknown raw constructs become explicit `raw_block` nodes so no byte of the document is ever lost or silently dropped.
  - Compiles both natively (for Rust backend/tests/export) and to `wasm32-unknown-unknown` (`wasm-bindgen 0.2.129`) for the frontend editor, guaranteeing 100% agreement between frontend and backend on block spans and serialization.
- **Canonical document (`crates/document-core`):**
  - Stores `bom: Option<Bom>`, `crlf: bool`, `lead: String`, `blocks: Vec<Block { text: String, sep: String }>`, `version: u64`, `saved_version: u64`.
  - `to_bytes()` concatenates `bom + lead + blocks[i].text + blocks[i].sep` — guaranteeing byte-identical output for untouched documents and untouched blocks.
  - Edits arrive from the editor as block-range `Patch { base_version, start, delete, insert: Vec<String> }`, normalizing newlines of *inserted* blocks only to match the document's line ending style while leaving untouched blocks byte-identical.
  - External changes produce reload or conflict states (never silent overwrite).

### 5.4 MathJax 4 & LaTeX Rendering Design

- **Runtime engine:** MathJax 4 (`mathjax` + `@mathjax/mathjax-newcm-font`) with SVG output (`tex-svg.js`), matching Typora 1's MathJax pipeline:
  - Loads lazily on first formula detection (`$$`, `` ```math ``, or inline `$...$`) from `/vendor/mathjax/` and `/vendor/@mathjax/`.
  - Enables `[tex]/textmacros` and `ui/safe` (blocking `javascript:` and `data:` in `\href`, dropping unsafe ids/classes/styles).
  - Includes Typora's iTeX/HTML-style convenience macros (`\R`, `\C`, `\N`, `\Z`, `\Q`, `\H`, `\rarr`, `\larr`, `\part`, `\infin`, etc.) and configurable display equation auto-numbering (`autoNumberMath` preference).
- **Windows Vite vendor fix (required regression test):**
  - Both Vite dev middleware (`vendorFile`) and production bundling (`walk` in `generateBundle`) MUST normalize URL and relative file paths with POSIX forward slashes (`path.posix.normalize` and `.replace(/\\/g, "/")`), avoiding the Windows backslash bug documented in Spike 003.
  - Add an automated regression test verifying `/vendor/mathjax/tex-svg.js` and font dynamic chunks return JavaScript (not 404 or HTML fallback) on Windows.
- **Editing UX:**
  - **Inline math (`$...$`):** Renders inline SVG inside `.md-inline-math`; when the caret enters the span, reveals the raw `$...$` source with a floating live-rendered MathJax SVG preview tooltip directly below.
  - **Display math (`$$...$$` or `` ```math ``):** Renders centered SVG inside `.md-math-block`; clicking or arrowing into it opens an inline TeX code editor (with syntax highlighting) paired with live-updating SVG preview underneath, collapsing back to clean SVG when focus leaves.
- **Export parity (Our call — isolated static SVG pre-rendering):**
  - Because standalone HTML export strips all `<script>` tags (§3.5) and never prints the live editor DOM, `crates/export-service` defines a pure-Rust `StaticSvgRenderer` trait (defaulting to a fixture/map-backed renderer so `cargo test -p jotter-export-service` stays fast and self-contained without requiring Node or a browser).
  - At export time inside the Tauri shell, `src/` feeds **only** the extracted raw TeX strings (inline/display math) and raw Mermaid/flowchart.js diagram source strings into a dedicated isolated hidden render pass using the app's bundled MathJax 4 / Mermaid / flowchart.js assets, collects the resulting clean static `<svg>` fragments (sanitized with zero `<script>` or event handlers), and passes them to `export-service`.
  - `export-service` injects those static SVGs into the clean standalone HTML document (and hands that same clean HTML to headless Edge/Chrome via `render.rs` for PDF and PNG exports). Both math equations and Mermaid/flowchart.js diagrams render offline in HTML, PDF, and PNG with zero live-DOM leakage and zero external Node dependency.

### 5.5 Unmodified Typora 1 CSS Theme Loading (`jotter-theme://`)

To satisfy the non-negotiable requirement **"Do not rewrite theme CSS; preserve original bytes and relative asset URLs"**:
- Register a Tauri custom URI scheme protocol `jotter-theme` scoped strictly to the approved themes directory (`ThemeService` allowlist).
- The frontend loads stylesheets via `<link rel="stylesheet">` tags in exact Typora 1 cascade order:
  1. `base.css` (Jotter's Typora 1 compatibility DOM base styles — bundled with app)
  2. `http://jotter-theme.localhost/<theme>.css` (unmodified original bytes from disk)
  3. `http://jotter-theme.localhost/base.user.css` (if present, unmodified)
  4. `http://jotter-theme.localhost/<theme>.user.css` (if present, unmodified)
- Relative `url('./theme-assets/font.woff2')` and `@import './extra.css'` inside the theme CSS resolve natively through the browser against `http://jotter-theme.localhost/` — **zero regex CSS rewriting**.
- **Remote resource policy & per-request logging (Our call — portable CSP + violation forwarding + reload on toggle):**
  - Default WebView2 CSP blocks all remote `http://`/`https://` images, fonts, stylesheets, and frames (allowing only `'self'`, `jotter-theme:`, `jotter-asset:`, `data:`, `blob:`, and IPC).
  - Both static theme CSS URLs (audited by `ThemeService`) and runtime Markdown/chained-`@import` blocked requests (captured via `securitypolicyviolation` listeners forwarded over IPC to Rust) are recorded in the per-session blocked-resource log.
  - When the user toggles "Allow remote resources" in Preferences, the setting is persisted and the document WebView reloads with the updated policy while restoring the active document, scroll position, and selection — keeping the implementation portable Tauri 2 without Windows-only WebView2 COM hooks.
- Local images referenced from Markdown documents resolve through a second scoped custom protocol `jotter-asset://localhost/<window-label>/...` strictly scoped to that specific window's open document directory/workspace root (so Window A cannot read assets from Window B's folder), rejecting path traversal and sensitive directories.

### 5.6 Typora 1 Compatibility DOM & Theme Coverage

- The ProseMirror schema and NodeViews emit Typora 1's established element IDs and class names so unmodified Typora 1 themes work directly:
  - Layout chrome: `#typora-sidebar`, `.sidebar-tabs`, `.outline-content`, `.file-tree-node`, `<content>`, `#write`, `#typora-source`, `footer.ty-footer`, `#sidebar-btn`, `#toggle-sourceview-btn`, `#footer-word-count`.
  - Document nodes: `h1..h6`, `p`, `blockquote`, `ul`, `ol`, `li.task-list-item`, `pre.md-fences` (CodeMirror 5), `table` / `thead` / `tbody` / `tr` / `th` / `td`, `pre.md-meta-block` (YAML front matter), `.md-math-block`, `.md-inline-math`, `.md-diagram-panel`, `.md-toc`, `.md-footnote`, `.md-alert` (GitHub callouts), `mark` (highlight), `sup`, `sub`, `hr`, `img`.
  - Body state classes: `.pin-outline` (sidebar open), `.typora-sourceview-on` (source mode), `.on-focus-mode`, `.ty-typewriter-mode`, `.on-search-panel-open`.
- **Phase 4 / Milestone 1 exit bar (per `TYPORA_RUST_REWRITE_INSTRUCTIONS.md`):**
  - Known gaps from Spike 002 (e.g., Marpora's 30.66% static selector coverage and `ul-list` vs `task-list` class naming) are audited and high-impact structural mismatches (`ul-list`/`task-list`, sidebar, outline, footer, tables, code fences, math, focus/typewriter, source mode) are fixed.
  - Phase 4 closes as `candidate-only` once all 12 corpus themes (`GitHub`, `Night`, `Newsprint`, `Pixyll`, `Whitey`, `Solarized Light`, `Solarized Dark`, `Dropbox`, `Han`, `Barfi`, `Formal Light Pro`, `Formal Dark Pro`) load unmodified via `jotter-theme://`, render cleanly at 1200×900 (100%/150%/200% DPI), and produce individual per-theme screenshot/computed-style/resource reports with zero CSS rewriting. Upgrading any theme or feature from `candidate-only` to `parity-tested` requires approved Typora 1 reference captures from Shawon for differential testing.

### 5.7 Multi-Window Typora 1 Flow, Native Menus, and Dialogs (Windows 11)

- **Multi-window session architecture (Typora 1 flow):**
  - `AppState` maintains `HashMap<WindowLabel, WindowSession>`, where each document window owns its own `Document`, `FileStamp`, active `PathBuf`, dirty state, workspace folder root, per-window file watcher registration, and window-scoped `jotter-asset://localhost/<window-label>/...` allowlist.
  - Matches Typora 1 window lifecycle:
    - `File → New` opens a new Untitled document window.
    - `File → Open…` opens the chosen file in the current window if it is an unmodified empty Untitled document, otherwise opens a new window (or focuses the existing window if that file is already open).
    - Clicking a file in the `Files` sidebar switches the document in that window (prompting to save if dirty), matching Typora 1's folder-workspace flow.
    - `File → Close Window` closes only the focused window (prompting if dirty); `File → Exit` checks all dirty windows cleanly before exiting with zero orphaned processes.
  - Native OS menu actions dispatch to the currently focused window; window-specific menu checkmarks (`Source Code Mode`, `Focus Mode`, `Typewriter Mode`, `Toggle Sidebar`, active `Theme`) sync automatically on `WindowEvent::Focused(true)`.
- **Native OS Menu Bar (Tauri 2):**
  - `File`: New, Open…, Open Folder…, Open Recent (submenu), Save, Save As…, Reload from Disk, Export (HTML, HTML without styles, PDF, Image), Preferences…, Close Window, Exit.
  - `Edit`: Undo, Redo, Cut, Copy, Copy as Markdown, Paste, Paste as Plain Text, Select All, Find, Find and Replace, Whitespace & Line Endings submenu.
  - `Paragraph`: Heading 1–6, Paragraph, Table…, Code Fences, Math Block, Quote, Ordered List, Unordered List, Task List, Horizontal Line, Table of Contents, YAML Front Matter.
  - `Format`: Strong, Emphasis, Underline, Code, Strike, Inline Math, Highlight, Superscript, Subscript, Hyperlink, Image, Clear Format.
  - `View`: Toggle Sidebar (`Ctrl+Shift+L`), Outline, Files, Source Code Mode (`Ctrl+/`), Focus Mode, Typewriter Mode, Status Bar, Zoom In / Out / Reset.
  - `Themes`: Dynamic radio list of bundled + discovered Typora 1 `.css` themes + "Open Themes Folder…".
  - `Help`: About Jotter.
- **Native Windows / Overlays:**
  - `Preferences` and `About` open as separate native Tauri top-level windows (zero overlay clipping).
  - Unsaved-changes prompt, Open/Save/Export/Folder pickers use native OS dialogs.
  - Find/Replace bar, Table Insert/Edit popover, Quick Open, Word Count popover, and Context Menu render inside WebView2 above `#write` and are verified with both pixel and real keyboard/mouse input tests.

---

## 6. Decisions Made vs. Calls Left to the Builder

### Decided by Shawon
- Target UI layout and chrome: exact Typora 1 Windows layout from the provided screenshot (native menu bar, themed `Files` / `Outline` left sidebar, single-pane `#write` WYSIWYG surface, minimal bottom footer `<`, `</>`) and `0 Words`.
- Live MathJax / LaTeX rendering matching Typora.
- Architecture: **Approach A** — Tauri 2 native shell + Rust `comrak` core (native + WASM) + ProseMirror Typora 1 compatibility DOM + MathJax 4 + CodeMirror 5 source mode, adapting reviewed Apache-2.0 modules from `marpora` (stripped of AI/LLM/Marp slide code) and keeping Jotter's clean Rust backend crates.
- Licensing: relicense workspace-wide to `Apache-2.0` (single `LICENSE`, `NOTICE` crediting Mohammad Askari / Marpora, remove `LICENSE-MIT`).
- Repo cleanup: keep the useful uncommitted backend work (`export-service/src/render.rs`, `src/settings.rs`, `file-service` file-tree, `tests/host-native-uia.ps1`) and remove the broken frontend, `crates/editor-core`, hand-rolled `document-core` parser, and stale debug/PID artifacts.
- Windowing: full Typora 1 multi-window flow from Milestone 1 (per-window document sessions, watchers, and window-scoped asset allowlists).
- Clean-room boundaries and `TYPORA_RUST_REWRITE_INSTRUCTIONS.md` constraints remain in force.

### Our Calls (Explicit Proposals for Shawon to Verify)
1. **Unmodified theme serving via `jotter-theme://` custom protocol** instead of `marpora`'s `rebaseCss` string rewriting, to strictly satisfy §2.5 of `TYPORA_RUST_REWRITE_INSTRUCTIONS.md`.
2. **Export static SVG rendering via `StaticSvgRenderer` trait + isolated hidden render pass** (fed only raw TeX and Mermaid/flowchart.js strings — never the live editor DOM) so standalone HTML, PDF, and PNG exports render both math and diagrams cleanly offline with zero `<script>` tags and zero external Node requirement.
3. **Portable CSP + `securitypolicyviolation` forwarding + reload on policy toggle** for "Allow remote resources" and per-request logging, avoiding fragile Windows-only WebView2 COM hooks while keeping remote requests strictly blocked by default.
4. **Phase 4 / 12-theme corpus exit bar:** all 12 themes load unmodified via `jotter-theme://` with high-impact Typora 1 DOM mismatches closed and individual per-theme reports recorded as `candidate-only` (upgrading to `parity-tested` only after approved Typora 1 reference captures are supplied).
5. **CodeMirror 5 for Source Mode and fenced code blocks** (matching `marpora` and Typora 1's `.CodeMirror` / `.cm-*` CSS selectors so Typora 1 source-mode theme rules like Pixyll's heading/cursor colors work unmodified — CodeMirror 6 uses incompatible `.cm-line`/`.cm-content` DOM classes).
6. **SolidJS + TypeScript** for the thin browser chrome wrapper (`App`, `Sidebar`, `SearchPanel`, `TableDialog`, `WordCount`, `Preferences`) around ProseMirror, matching the reviewed `marpora` modules to avoid unnecessary translation churn.
7. **Bundled clean-room default themes (`jotter-light` / `jotter-dark`)** adapted from Apache-2.0 Marpora themes so first launch is polished without bundling any proprietary Typora theme.

### Left to the Builder (Implementation Plan Details)
- Exact TypeScript module decomposition and internal IPC command payload structs (within `crates/ipc` validation rules).
- Exact sequencing of vertical slices inside the implementation plan (e.g., Phase 1 host + `crates/md`/`document-core` foundation → Phase 2 ProseMirror `#write` + Typora 1 UI chrome + Source Mode → Phase 3 MathJax 4 + tables/blocks/inline reveal/IME → Phase 4 `jotter-theme://` + 12-theme corpus audit → Phase 5 clean export with MathJax SVG → Phase 6 hardening & E2E/UIA verification).
- Specific Vite rollup chunking, Playwright fixture helpers, and Windows UIA test harness details.
- Exact CSS token mapping for `jotter-light.css` and `jotter-dark.css` fallback themes.
