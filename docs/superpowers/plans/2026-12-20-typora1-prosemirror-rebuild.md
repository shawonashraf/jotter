# Jotter Typora 1 ProseMirror Rebuild Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rebuild Jotter into a clean-room, Apache-2.0, multi-window Typora 1–compatible desktop Markdown editor on Windows 11 with a `comrak 0.59` byte-preserving Rust core (native + WASM), single-pane ProseMirror WYSIWYG `#write` UI matching Shawon's Typora 1 reference screenshot, live MathJax 4 LaTeX rendering, unmodified Typora 1 `.css` runtime theme loading, and clean dedicated HTML/PDF/PNG export.

**Architecture:** Tauri 2 / Wry owns the native Windows shell, OS menu bar (`File`, `Edit`, `Paragraph`, `Format`, `View`, `Themes`, `Help`), multi-window document sessions (`HashMap<WindowLabel, WindowSession>`), native file/Preferences/About windows, and scoped URI protocols (`jotter-theme://` for unmodified theme CSS/assets and window-scoped `jotter-asset://` for local document images). `crates/md` (`comrak 0.59`) compiles natively for `crates/document-core` / `crates/export-service` and to WASM for the SolidJS + TypeScript + ProseMirror + CodeMirror 5 + MathJax 4 browser editing layer, adapting reviewed Apache-2.0 modules from `marpora` (stripped of AI/LLM/Marp slide code) while preserving Jotter's clean Rust backend crates.

**Tech Stack:** Rust `1.100.1` (`wasm32-unknown-unknown`, `wasm-bindgen 0.2.129`), `comrak 0.59`, `tauri 2.9.5`, `rfd 0.15`, `proptest 1`, Vite 8, SolidJS, TypeScript, ProseMirror, CodeMirror 5, MathJax 4 (`mathjax`, `@mathjax/mathjax-newcm-font`), `mermaid`, `flowchart.js`, `dompurify`, Vitest, Playwright.

**Spec:** [2026-12-20-typora1-prosemirror-rebuild-design.md](file:///C:/Users/Shawon/Projects/jotter/docs/superpowers/specs/2026-12-20-typora1-prosemirror-rebuild-design.md)

## Global Constraints

- **Clean-room only:** Never read, inspect, decompile, or copy from Typora's proprietary binaries, ASAR, `atom.compiled.dist.jsc`, `atom.strings.txt`, built-in themes, fonts, or personal user profiles. Use only synthetic fixtures, public docs, approved manual captures, and reviewed open-source code.
- **License & attribution:** Workspace-wide `Apache-2.0` (remove `LICENSE-MIT`, keep `LICENSE-APACHE`/`LICENSE`). Update `NOTICE` to credit Mohammad Askari and Marpora (`https://github.com/farvisun/marpora`, commit `0c33b171d59484fd9e15a36aabf391772c3cdcd0`) per Apache-2.0 §4(d), and log every adapted module in `DEPENDENCIES.md`.
- **Pinned toolchain:** Pin `rust-toolchain.toml` to `channel = "1.100.1"` with `targets = ["wasm32-unknown-unknown"]` (never alter the user's global default toolchain); use `wasm-bindgen 0.2.129`.
- **No CSS rewriting:** Never rewrite user theme `.css` bytes or relative `url(...)`/`@import` paths at runtime; serve original bytes via `jotter-theme://`.
- **No live-DOM export:** Never print or serialize the live editor DOM; strip all `<script>` and inline `on*` handlers in standalone HTML export; disable YAML front-matter export overrides by default.
- **Security defaults:** Block remote `http://`/`https://` fonts/images by default via WebView2 CSP and log every blocked request; block sensitive directories (`.ssh`, `.gnupg`, `.aws`, `.kube`) and cross-window path escapes.
- **Strict TDD & honest status:** Write failing tests first, verify failure, implement minimal passing code, verify green. Keep features marked `candidate-only` until Shawon supplies approved Typora 1 reference captures.
- **Windows 11 x64 first & clean exit:** Use `Control` shortcuts and wait for `selectionchange` in Windows Playwright tests; normalize `/vendor/` URLs and bundle paths with POSIX forward slashes; leave zero orphaned Vite, browser, or WebView2 processes.

## Review Focus

1. **Malformed & edge-case Markdown byte preservation:** Unclosed code fences, deeply nested blockquotes, link reference definitions (`[id]: url`), and trailing whitespace must parse without panic and round-trip byte-identically when untouched (pinned in Task 2).
2. **Surgical single-block edits on CRLF + UTF-8 BOM + emoji/CJK files:** Editing block `k` in a CRLF document with UTF-8 BOM, emoji, and untouched reference links must rewrite only block `k` while preserving the BOM, CRLF line endings, and exact bytes of every other block (pinned in Task 3).
3. **Active-content sanitization inside math/diagram SVGs and raw HTML during export:** Malicious `<script>` tags, `onload=` handlers, and `\href{javascript:...}` inside Markdown or rendered SVG fragments must be stripped and recorded in `ExportReport.transformations` without mutating canonical source (pinned in Task 4 & Task 8).
4. **Cross-window & traversal isolation on custom URI protocols:** Window A must receive `403`/`404` when requesting files from Window B's directory via `jotter-asset://`, and `..` traversal or sensitive paths (`.ssh`, `.aws`) must be rejected on both `jotter-theme://` and `jotter-asset://` (pinned in Task 5).
5. **Real IME composition & ZWJ emoji grapheme navigation:** CDP `imeSetComposition` inside bold/italic spans and Left/Right arrow keys across multi-codepoint emoji (`👨‍👩‍👧‍👦`) must not split surrogate pairs, duplicate text, or corrupt block sync offsets (pinned in Task 7).

---

## File Map Overview

- **Workspace root:** `rust-toolchain.toml`, `Cargo.toml`, `LICENSE`, `NOTICE`, `DEPENDENCIES.md`, `.gitignore`, `tauri.conf.json`, `README.md`
- **`crates/md/` (new):** `Cargo.toml`, `src/{lib.rs,options.rs,parse.rs,pm.rs,serialize.rs,wasm.rs}`, `tests/roundtrip.rs`
- **`crates/document-core/` (rewritten):** `Cargo.toml`, `src/{lib.rs,document.rs,error.rs}`, `tests/document.rs`
- **`crates/editor-core/` (deleted)**
- **`crates/file-service/` (kept & aligned):** `src/{lib.rs,service.rs,fs.rs,recents.rs,stamp.rs,error.rs}`, `tests/file_service.rs`
- **`crates/theme-service/` (kept & aligned):** `src/{lib.rs,service.rs,css.rs,error.rs}`
- **`crates/ipc/` (kept & aligned):** `src/{lib.rs,message.rs,router.rs,error.rs}`
- **`crates/export-service/` (kept & upgraded):** `Cargo.toml`, `src/{lib.rs,export.rs,extensions.rs,svg.rs,render.rs,resources.rs,sanitize.rs,yaml.rs,options.rs,pandoc.rs,error.rs}`, `tests/{export.rs,render.rs}`
- **`src/` (refactored multi-window Tauri 2 shell):** `main.rs`, `lib.rs`, `app.rs`, `state.rs`, `menu.rs`, `protocols.rs`, `commands.rs`, `export_bridge.rs`, `windows.rs`, `settings.rs`
- **`frontend/` (rebuilt SolidJS + TypeScript + ProseMirror + CodeMirror 5 + MathJax 4):** `package.json`, `tsconfig.json`, `vite.config.ts`, `index.html`, `preferences.html`, `about.html`, `export-render.html`, `src/{main.tsx,md.ts,ipc.ts,ipc-tauri.ts,cm.ts,math.ts,diagram.ts,export-render.ts}`, `src/chrome/{App.tsx,Sidebar.tsx,WordCount.tsx,SearchPanel.tsx,TableDialog.tsx,QuickOpen.tsx,theme.ts,store.ts,search.ts,library.ts}`, `src/editor/*`, `src/prefs/*`, `src/about/*`, `src/styles/{base.css,codemirror.css,preferences.css}`, `public/themes/{jotter-light.css,jotter-dark.css}`, `tests/*`, `e2e/*`
- **`tests/`:** `settings.rs`, `host-native-uia.ps1`

---

### Task 1: Workspace Apache-2.0 Relicensing, Toolchain Pin, & Broken Code Removal

**Files:**
- Create: `rust-toolchain.toml`
- Modify: `Cargo.toml`, `NOTICE`, `DEPENDENCIES.md`, `.gitignore`
- Delete: `LICENSE-MIT`, `crates/editor-core/`, `frontend/`, `web/`, `src/offsets.rs`, `tests/offsets.rs`, stale `docs/evidence/*-pid.txt`, stale `docs/evidence/debug-app-*.log`
- Keep (uncommitted backend work): `crates/export-service/src/render.rs`, `crates/export-service/tests/render.rs`, `src/settings.rs`, `tests/settings.rs`, `crates/file-service/src/{fs.rs,lib.rs,service.rs}`, `crates/file-service/tests/file_service.rs`, `tests/host-native-uia.ps1`

**Interfaces:**
- Consumes: Existing `crates/file-service`, `crates/theme-service`, `crates/ipc`
- Produces: Clean Apache-2.0 workspace pinned to Rust `1.100.1` (`wasm32-unknown-unknown`) with `comrak = "0.59"` and `proptest = "1"` declared in `[workspace.dependencies]`

- [ ] **Step 1: Verify local toolchain and remove obsolete broken artifacts**

Delete `LICENSE-MIT`, `crates/editor-core/`, `frontend/`, `web/`, `src/offsets.rs`, `tests/offsets.rs`, and stale `docs/evidence/*-pid.txt` / `docs/evidence/debug-app-*.log`. Do NOT delete `crates/export-service/src/render.rs`, `src/settings.rs`, `tests/settings.rs`, `crates/file-service/`, or `tests/host-native-uia.ps1`.

- [ ] **Step 2: Create `rust-toolchain.toml` and update `.gitignore`**

Write `rust-toolchain.toml`:
```toml
[toolchain]
channel = "1.100.1"
targets = ["wasm32-unknown-unknown"]
```
Add to `.gitignore`:
```gitignore
frontend/test-results/
docs/evidence/*-pid.txt
docs/evidence/debug-app-*.log
frontend/src/md/pkg/
```

- [ ] **Step 3: Relicense workspace to `Apache-2.0` and update `NOTICE` & `DEPENDENCIES.md`**

In `Cargo.toml`:
- Set `[workspace.package]` `license = "Apache-2.0"`.
- Remove `"crates/editor-core"` from `members` (and remove `jotter-editor-core` dependency from root `[dependencies]`).
- Add `proptest = "1"` and `unicode-width = "0.2.3"` to `[workspace.dependencies]` (keep `comrak` upgrade to `0.59` coordinated with Tasks 2 & 4, or add `comrak-59` / bump directly when updating `export-service` in Task 4 — bump `comrak = { version = "0.59", default-features = false }` in Task 2 for `crates/md` and unify in Task 4).
- Copy `LICENSE-APACHE` to `LICENSE` (keeping `LICENSE-APACHE` or standardizing on `LICENSE` as Apache-2.0).
- Update `NOTICE` to explicitly include Mohammad Askari / Marpora Apache-2.0 §4(d) attribution (`Copyright 2026 Mohammad Askari`, `https://github.com/farvisun/marpora`, commit `0c33b171d59484fd9e15a36aabf391772c3cdcd0`).
- Update `DEPENDENCIES.md` to record workspace license `Apache-2.0` and planned adapted Marpora modules.

- [ ] **Step 4: Run verification on kept backend crates**

Run: `rustc --version`
Expected: `rustc 1.100.1 ...`

Run: `cargo test -p jotter-file-service -p jotter-theme-service -p jotter-ipc`
Expected: All unit/integration tests in `file-service`, `theme-service`, and `ipc` pass.

- [ ] **Step 5: Commit workspace baseline cleanup**

```powershell
git add rust-toolchain.toml Cargo.toml LICENSE NOTICE DEPENDENCIES.md .gitignore crates/file-service crates/theme-service crates/ipc src/settings.rs tests/settings.rs tests/host-native-uia.ps1
git add -u LICENSE-MIT crates/editor-core frontend web src/offsets.rs tests/offsets.rs
git commit -m "chore: relicense workspace to Apache-2.0, pin Rust 1.100.1, and remove legacy split-pane editor"
```

---

### Task 2: Rust Markdown ⇄ ProseMirror Engine (`crates/md`, Native & WASM)

**Files:**
- Create: `crates/md/Cargo.toml`
- Create: `crates/md/src/lib.rs`
- Create: `crates/md/src/options.rs`
- Create: `crates/md/src/pm.rs`
- Create: `crates/md/src/parse.rs`
- Create: `crates/md/src/serialize.rs`
- Create: `crates/md/src/wasm.rs`
- Test: `crates/md/tests/roundtrip.rs`
- Modify: `Cargo.toml` (add `"crates/md"` to workspace members)

**Interfaces:**
- Consumes: `comrak = "0.59"`, `serde`, `serde_json`, `unicode-width = "0.2.3"`, optional `wasm-bindgen = "0.2.129"`
- Produces (`jotter_md`):
  - `pub struct Flavor { pub inline_math: bool, pub highlight: bool, pub subscript: bool, pub superscript: bool }` (`Default`, `Flavor::all()`)
  - `pub fn options(flavor: &Flavor) -> comrak::Options<'static>`
  - `pub mod pm { pub struct Node { pub kind: String, pub attrs: Map<String, Value>, pub content: Vec<Node>, pub text: Option<String>, pub marks: Vec<Mark> }; pub struct Mark { pub kind: String, pub attrs: Map<String, Value> }; pub const MARK_ORDER: [&str; 8]; pub fn mark_rank(kind: &str) -> usize; }`
  - `pub struct Parsed { pub doc: pm::Node, pub blocks: Vec<Range<usize>> }`
  - `pub fn parse(src: &str, flavor: &Flavor) -> Parsed`
  - `pub fn block_spans(src: &str, flavor: &Flavor) -> Vec<Range<usize>>`
  - `pub const BLOCK_SEP: &str`
  - `pub fn serialize_block(node: &pm::Node) -> String`
  - `pub fn serialize_doc(doc: &pm::Node) -> String`
  - WASM exports (`#[cfg(feature = "wasm")]`): `parse(src: &str, flavor_json: &str) -> Result<String, JsError>`, `serializeBlocks(blocks_json: &str) -> Result<Vec<String>, JsError>`, `serializeDoc(doc_json: &str) -> Result<String, JsError>`

- [ ] **Step 1: Scaffold `crates/md/Cargo.toml` and write failing round-trip + Review Focus #1 tests**

Add `"crates/md"` to root `Cargo.toml` members. Create `crates/md/Cargo.toml` with `crate-type = ["rlib", "cdylib"]`, `comrak = { version = "0.59", default-features = false }`, feature `wasm = ["dep:wasm-bindgen"]`, and `proptest` dev-dependency.

Write `crates/md/tests/roundtrip.rs` with tests covering:
- `blocks_partition_all_non_whitespace_bytes`: verifies `parse(src, &Flavor::all())` yields `doc.content.len() == blocks.len()` and gaps between `blocks[i].end..blocks[i+1].start` contain only whitespace.
- `math_blocks_and_inline_math_roundtrip`: verifies `$$\int_0^1 x^2\,dx$$` and `$E = mc^2$` parse to `math_block` / `math_inline` (when `inline_math: true`) and serialize back identically.
- `gfm_table_tasklist_frontmatter_footnote_roundtrip`: verifies tables with column alignments, `- [x]` / `- [ ]` task lists, `---` YAML front matter, and `[^1]` footnotes parse to expected ProseMirror node kinds and round-trip cleanly.
- `malformed_and_edge_markdown_preserves_bytes` (Review Focus #1): tests unclosed code fence ```` ```rust\nfn main() ````, deeply nested blockquotes (`> > > > deep`), link reference definitions (`[ref]: https://example.com "title"`), and trailing whitespace — asserting no panic, `raw_block` preservation for reference definitions, and exact non-whitespace byte coverage.
- `proptest_arbitrary_markdown_never_panics_or_drops_bytes`: proptest verifying `block_spans` matches `parse().blocks` and spans are strictly monotonic within `0..=src.len()`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jotter-md`
Expected: FAIL (unimplemented module symbols).

- [ ] **Step 3: Implement `crates/md/src/{lib.rs,options.rs,pm.rs,parse.rs,serialize.rs,wasm.rs}`**

Adapt the reviewed Apache-2.0 `marpora/crates/md/src/*` implementation (preserving Apache-2.0 header/attribution), verifying support for GFM tables, tasklists, strikethrough, autolinks, footnotes, YAML front matter (`---`), display `$$` math, optional inline `$` math, highlight `==`, superscript `^`, subscript `~`, GitHub alerts (`> [!NOTE]`), `[TOC]` (`toc` node), and `raw_block` fallback for reference definitions/unmodeled constructs.

- [ ] **Step 4: Run native tests AND verify WASM build + `wasm-bindgen`**

Run: `cargo test -p jotter-md`
Expected: PASS (all unit + proptest round-trip tests pass).

Run: `cargo build -p jotter-md --features wasm --target wasm32-unknown-unknown --release`
Expected: Exit code 0, produces `target/wasm32-unknown-unknown/release/jotter_md.wasm`.

- [ ] **Step 5: Commit `crates/md`**

```powershell
git add Cargo.toml Cargo.lock crates/md
git commit -m "feat(md): add comrak 0.59 Markdown to ProseMirror engine with WASM target"
```

---

### Task 3: Byte-Preserving Document Core (`crates/document-core`) & `file-service` Alignment

**Files:**
- Rewrite: `crates/document-core/Cargo.toml`, `crates/document-core/src/{lib.rs,document.rs,error.rs}`
- Delete obsolete parser files: `crates/document-core/src/{block.rs,inline.rs,line.rs,parser.rs}` and old tests `crates/document-core/tests/{editing.rs,inline.rs,round_trip.rs}` (migrating all relevant CRLF/BOM/Unicode/patch assertions into `crates/document-core/tests/document.rs`)
- Modify: `crates/file-service/src/service.rs`, `crates/file-service/tests/file_service.rs` (adapt to rewritten `Document` API)
- Test: `crates/document-core/tests/document.rs`

**Interfaces:**
- Consumes: `jotter_md::{Flavor, block_spans, parse, pm::Node}`
- Produces (`jotter_document_core`):
  - `pub enum Bom { Utf8 }`
  - `pub enum LineEnding { Lf, CrLf, Cr, Mixed, None }`
  - `pub struct Block { pub text: String, pub sep: String }`
  - `pub struct Patch { pub base_version: u64, pub start: usize, pub delete: usize, pub insert: Vec<String> }`
  - `pub struct RemotePatch { pub version: u64, pub start: usize, pub delete: usize, pub insert: Vec<Node> }`
  - `pub enum DocumentError { MalformedUtf8 { valid_up_to: usize, error_len: Option<usize> }, StaleVersion { base: u64, current: u64 }, OutOfRange { start: usize, delete: usize, len: usize }, InvalidReplacement(&'static str) }`
  - `pub struct Document` with:
    - `from_bytes(bytes: &[u8]) -> Result<Self, DocumentError>`
    - `from_utf8(source: impl Into<String>) -> Self`
    - `to_bytes(&self) -> Vec<u8>`
    - `as_str(&self) -> String` (or cached `&str` synchronized on `apply` / `replace_all`)
    - `bom(&self) -> Option<Bom>`, `line_ending(&self) -> LineEnding`, `has_final_newline(&self) -> bool`
    - `blocks(&self) -> &[Block]`, `version(&self) -> u64`, `is_dirty(&self) -> bool`, `mark_saved(&mut self, version: u64)`
    - `apply(&mut self, patch: &Patch) -> Result<u64, DocumentError>`
    - `replace_all(&mut self, new_source: &str) -> Result<RemotePatch, DocumentError>` (used for Source Mode commit & external reload diffing)

- [ ] **Step 1: Write failing tests in `crates/document-core/tests/document.rs` (including Review Focus #2)**

Write tests covering:
- `untouched_document_is_byte_identical`: tests LF, CRLF, UTF-8 BOM, empty doc, missing final newline, trailing spaces, setext headings, reference links, front matter, math, raw HTML — `Document::from_bytes(raw)?.to_bytes() == raw`.
- `malformed_utf8_is_rejected`: invalid UTF-8 byte sequence returns `Err(DocumentError::MalformedUtf8 { .. })`.
- `single_block_patch_preserves_crlf_bom_and_untouched_blocks` (Review Focus #2): builds a CRLF document with UTF-8 BOM, CJK/emoji (`你好 👨‍👩‍👧‍👦`), a reference link `[a]: https://example.com`, and 3 blocks; applies `Patch { base_version: 0, start: 1, delete: 1, insert: vec!["Updated\nline".into()] }`; asserts BOM retained, line ending remains CRLF, inserted newline normalized to `\r\n`, and blocks 0 and 2 retain their exact original bytes.
- `stale_version_and_out_of_range_patch_rejected`: asserts `Err(DocumentError::StaleVersion { .. })` and `Err(DocumentError::OutOfRange { .. })`.
- `replace_all_computes_minimal_remote_patch`: verifies changing one middle block via `replace_all` produces a `RemotePatch` touching only that block index and advancing `version`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jotter-document-core`
Expected: FAIL (missing `Patch`, `RemotePatch`, `apply`, `replace_all`).

- [ ] **Step 3: Implement `crates/document-core` using `jotter-md::block_spans` and update `crates/file-service`**

Implement `Document` adapting `marpora/crates/core/src/document.rs` (Apache-2.0) while keeping Jotter's `Bom`, `LineEnding`, `from_bytes`, `to_bytes`, and control-byte rejection (`\0` / disallowed control chars). Keep a synchronized canonical `source: String` cache so `as_str(&self) -> &str` remains zero-allocation for callers. Update `crates/file-service` tests/imports if any old `BlockKind` symbols were referenced.

- [ ] **Step 4: Run tests to verify both crates pass**

Run: `cargo test -p jotter-document-core -p jotter-file-service`
Expected: PASS (all round-trip, patch, BOM/CRLF, atomic save, conflict, and file-tree tests pass).

- [ ] **Step 5: Commit `document-core` rewrite**

```powershell
git add crates/document-core crates/file-service
git commit -m "feat(document-core): replace hand-rolled parser with comrak block-patch document model"
```

---

### Task 4: Clean Export Upgrade (`comrak 0.59` & `StaticSvgRenderer`)

**Files:**
- Modify: `Cargo.toml` (unify workspace `comrak = { version = "0.59", default-features = false, features = ["shortcodes"] }`), `crates/export-service/Cargo.toml`
- Create: `crates/export-service/src/svg.rs`
- Modify: `crates/export-service/src/{lib.rs,export.rs,extensions.rs,yaml.rs,render.rs,sanitize.rs}`
- Delete obsolete regex math/diagram hacks if replaced: `crates/export-service/src/{mathml.rs,diagram.rs}` (keep clean fallback if renderer is absent)
- Test: `crates/export-service/tests/{export.rs,render.rs,extensions.rs}`

**Interfaces:**
- Consumes: `jotter_document_core::Document`, `jotter_md::options`, `jotter_theme_service::ThemeBundle`
- Produces (`jotter_export_service`):
  - `pub trait StaticSvgRenderer { fn render_math(&self, tex: &str, display: bool) -> Result<String, ExportError>; fn render_diagram(&self, kind: &str, source: &str) -> Result<String, ExportError>; }`
  - `pub struct NoopSvgRenderer;` and `pub struct MapSvgRenderer { pub math: HashMap<(String, bool), String>, pub diagrams: HashMap<(String, String), String> }`
  - `pub struct ExportAssets { pub math: Vec<(String, bool)>, pub diagrams: Vec<(String, String)> }`
  - `ExportService::collect_renderables(document: &Document, options: &ExportOptions) -> ExportAssets`
  - `ExportService::export_html_with_renderer(document: &Document, theme: Option<&ThemeBundle>, options: &ExportOptions, renderer: &dyn StaticSvgRenderer) -> Result<ExportOutput, ExportError>` (with `ExportService::export_html(...)` delegating with `&NoopSvgRenderer`)
  - `ExportService::export_pdf_with_renderer(...)` and `ExportService::export_png_with_renderer(...)`

- [ ] **Step 1: Write failing tests for `StaticSvgRenderer` injection and Review Focus #3 sanitization**

In `crates/export-service/tests/export.rs` and `crates/export-service/tests/extensions.rs`, add tests:
- `collect_renderables_extracts_inline_block_math_and_diagrams`: feeds Markdown with `$a^2+b^2$`, `$$\int x\,dx$$`, ```` ```mermaid\ngraph TD; A-->B;\n``` ````, and ```` ```flow\nst=>start\n``` ````; asserts `collect_renderables` extracts all 4 exact `(source, ...)` items and ignores math-like tokens inside regular fenced code blocks.
- `export_html_injects_sanitized_static_svgs_without_scripts` (Review Focus #3): configures `MapSvgRenderer` returning `<svg onload="alert(1)"><script>evil()</script><path d="M0 0"/></svg>` for math and diagram; asserts exported HTML contains `<svg><path d="M0 0"/></svg>` inside `.md-inline-math` / `.md-math-block` / `.md-diagram-panel`, contains ZERO `<script` and ZERO `onload=`, records the stripping in `report.transformations`, and leaves `document.to_bytes()` untouched.
- `yaml_export_settings_disabled_by_default_and_honored_when_opted_in`: asserts front matter `export:` keys are ignored & reported by default, and applied only when `allow_yaml_export_settings = true`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p jotter-export-service`
Expected: FAIL (missing `StaticSvgRenderer`, `collect_renderables`, `export_html_with_renderer`, and `comrak 0.59` API updates).

- [ ] **Step 3: Implement `crates/export-service/src/svg.rs` and upgrade `export-service` to `comrak 0.59`**

- Unify `comrak` to `0.59` with `shortcodes` enabled across workspace.
- Walk the `comrak 0.59` AST (never naive regex over raw text) in `collect_renderables` and `export_html_with_renderer` so code blocks/inline code are never misparsed as math/diagrams.
- Emit Typora 1 compatibility HTML wrappers (`#write`, `.md-math-block`, `.md-inline-math`, `.md-diagram-panel`, `.md-alert`, `.md-toc`, `li.task-list-item`) with sanitized SVG fragments from `StaticSvgRenderer`.
- Ensure `export_pdf_with_renderer` and `export_png_with_renderer` render the exact same clean SVG-embedded HTML via headless Edge/Chrome in `render.rs`.

- [ ] **Step 4: Run full export test suite**

Run: `cargo test -p jotter-export-service`
Expected: PASS (all HTML, SVG sanitization, resource embedding, YAML opt-in, and headless PDF/PNG tests pass).

- [ ] **Step 5: Commit `export-service` upgrade**

```powershell
git add Cargo.toml Cargo.lock crates/export-service
git commit -m "feat(export-service): upgrade to comrak 0.59 and add sanitized static SVG renderer"
```

---

### Task 5: Multi-Window Typora 1 Tauri 2 Shell, Custom Protocols, & Security Boundary

**Files:**
- Modify: `Cargo.toml`, `tauri.conf.json`, `src/lib.rs`, `src/main.rs`, `src/settings.rs`
- Create: `src/state.rs`, `src/menu.rs`, `src/protocols.rs`, `src/commands.rs`, `src/export_bridge.rs`, `src/windows.rs`
- Modify/Replace: `src/app.rs`
- Modify: `crates/ipc/src/{message.rs,router.rs}` (add `Patch` & window-scoped validation)
- Test: `tests/protocols.rs`, `tests/multi_window.rs`, `tests/settings.rs`

**Interfaces:**
- Consumes: `jotter_document_core`, `jotter_file_service`, `jotter_theme_service`, `jotter_ipc`, `jotter_export_service`
- Produces:
  - `src/state.rs`: `WindowSession { id: String, path: Option<PathBuf>, document: Document, stamp: Option<FileStamp>, workspace_root: Option<PathBuf>, flags: WindowFlags }` and `AppState` managing `HashMap<String, WindowSession>` + blocked-resource log
  - `src/protocols.rs`:
    - `resolve_theme_request(themes_dir: &Path, uri_path: &str) -> Result<PathBuf, ProtocolError>` (served at `http://jotter-theme.localhost/...`, unmodified bytes, zero CSS rewriting)
    - `resolve_asset_request(sessions: &HashMap<String, WindowSession>, window_label: &str, uri_path: &str) -> Result<PathBuf, ProtocolError>` (served at `http://jotter-asset.localhost/<window-label>/...`, strictly scoped to that window's document/workspace root)
  - `src/menu.rs`: Native Windows OS menu bar (`File`, `Edit`, `Paragraph`, `Format`, `View`, `Themes`, `Help`) dispatching events to the focused window and syncing window checkmarks on `WindowEvent::Focused(true)`
  - `src/commands.rs`: Tauri IPC commands (`initial_document`, `apply_patch`, `replace_source`, `open_file_dialog`, `open_path`, `open_folder_dialog`, `list_files`, `recent_files`, `save_document`, `save_document_as`, `reload_document`, `check_external_change`, `list_themes`, `theme_manifest`, `get_settings`, `update_settings`, `report_blocked_resource`, `blocked_resources`, `export_document`, `export_render_complete`, `set_window_flags`, `open_preferences`, `open_about`, `app_info`)
  - `src/export_bridge.rs`: `TauriSvgRenderer` implementing `StaticSvgRenderer` by spinning up an isolated hidden Tauri WebView loading `export-render.html`, sending only raw TeX / diagram strings via event/IPC, receiving sanitized SVGs, and closing the hidden window cleanly on drop

- [ ] **Step 1: Write failing protocol isolation & multi-window lifecycle tests (Review Focus #4)**

Create `tests/protocols.rs` testing:
- `theme_protocol_serves_exact_bytes_and_blocks_traversal`: verifies `resolve_theme_request` resolves `github.css` and `github/font.woff2` inside `themes_dir`, returns exact unmodified bytes, and rejects `../secret.txt`, `%2e%2e/secret.txt`, and `.ssh/id_rsa`.
- `asset_protocol_isolates_windows_and_blocks_sensitive_paths` (Review Focus #4): creates Window `"main"` rooted in `dir_a` and Window `"doc-2"` rooted in `dir_b`; asserts Window `"main"` can load `dir_a/img.png` via `jotter-asset://localhost/main/img.png`, receives `Err(ProtocolError::Forbidden)` requesting `dir_b/img.png`, and receives `Err(ProtocolError::Forbidden)` for `../` traversal or `.aws/credentials`.

Create `tests/multi_window.rs` testing:
- `open_file_reuses_pristine_untitled_window_else_opens_new_window`: verifies Typora 1 flow — opening a file when focused window is an unmodified empty Untitled window loads in place; opening a second file allocates a new window session; opening an already-open path returns `OpenTarget::FocusExisting(label)`.
- `blocked_resource_log_records_csp_violations`: verifies `report_blocked_resource` deduplicates and logs blocked remote URLs per session, and updating `allow_remote` in `Settings` persists atomically via `SettingsFile`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --test protocols --test multi_window`
Expected: FAIL (missing `protocols` and `state` modules).

- [ ] **Step 3: Implement `src/{state.rs,protocols.rs,menu.rs,commands.rs,export_bridge.rs,windows.rs,app.rs}` and update `tauri.conf.json`**

- Update `tauri.conf.json`:
  - `frontendDist: "web"`, `devUrl: "http://127.0.0.1:1420"` (or `beforeDevCommand` / `beforeBuildCommand` cleanly configured).
  - Strict default CSP allowing `'self'`, `'wasm-unsafe-eval'`, `http://jotter-theme.localhost`, `http://jotter-asset.localhost`, `data:`, `blob:`, `ipc:`, `http://ipc.localhost` — blocking all remote `http://`/`https://` hosts by default.
- Update `src/settings.rs`: add `flavor: jotter_md::Flavor`, `auto_number_math: bool`, `show_status_bar: bool`, `themes_dir: Option<String>`, `allow_remote: bool`, `allow_yaml_export_settings: bool`.
- Implement `src/protocols.rs` registering `jotter-theme` and `jotter-asset` via `Builder::register_uri_scheme_protocol` with accurate MIME types (`text/css`, `font/woff2`, `font/ttf`, `image/png`, `image/svg+xml`, etc.) and strict canonicalization checks.
- Implement `src/menu.rs` with the exact 7 top-level menus from Shawon's screenshot (`File`, `Edit`, `Paragraph`, `Format`, `View`, `Themes`, `Help`) and Windows accelerators (`Ctrl+N`, `Ctrl+O`, `Ctrl+S`, `Ctrl+Shift+S`, `Ctrl+/`, `Ctrl+Shift+L`, `Ctrl+F`, `Ctrl+H`, `Ctrl+1..6`, `Ctrl+B`, `Ctrl+I`, `Ctrl+E`, `Ctrl+K`, `Ctrl+Shift+M`).
- Ensure `WindowEvent::CloseRequested` prompts only when that window is dirty and destroys all helper windows cleanly on exit.

- [ ] **Step 4: Run all Rust workspace tests & clippy**

Run: `cargo test --workspace`
Expected: PASS (all unit, protocol, multi-window, settings, file-service, theme-service, ipc, document-core, md, export-service tests pass).

Run: `cargo clippy --workspace --all-targets`
Expected: Zero errors/warnings.

- [ ] **Step 5: Commit multi-window Tauri shell & custom protocols**

```powershell
git add Cargo.toml Cargo.lock tauri.conf.json crates/ipc src tests/protocols.rs tests/multi_window.rs tests/settings.rs
git commit -m "feat(shell): add multi-window Typora 1 Tauri host, native menus, and scoped theme/asset protocols"
```

---

### Task 6: Frontend Foundation, WASM Bridge, Windows POSIX Vendor Plugin, & Typora 1 Chrome

**Files:**
- Create: `frontend/package.json`, `frontend/tsconfig.json`, `frontend/vite.config.ts`, `frontend/playwright.config.ts`
- Create: `frontend/index.html`, `frontend/preferences.html`, `frontend/about.html`, `frontend/export-render.html`
- Create: `frontend/src/{md.ts,ipc.ts,ipc-tauri.ts,main.tsx}`
- Create: `frontend/src/chrome/{App.tsx,Sidebar.tsx,WordCount.tsx,SearchPanel.tsx,TableDialog.tsx,QuickOpen.tsx,store.ts,search.ts,library.ts,theme.ts}`
- Create: `frontend/src/prefs/{main.tsx,Preferences.tsx}`, `frontend/src/about/{main.tsx,About.tsx}`
- Create: `frontend/src/styles/{base.css,codemirror.css,preferences.css}`
- Create: `frontend/public/themes/{jotter-light.css,jotter-dark.css}` (adapted clean-room Apache-2.0 Marpora default themes)
- Test: `frontend/tests/vendor-posix.test.ts`, `frontend/tests/chrome-layout.test.tsx`

**Interfaces:**
- Consumes: `jotter-md` WASM bundle (`frontend/src/md/pkg/jotter_md.js`), Tauri IPC commands from Task 5
- Produces:
  - `frontend/src/md.ts`: `initMd(): Promise<void>`, `parseMarkdown(src: string, flavor: Flavor): { doc: PMNodeJson; blocks: [number, number][] }`, `serializeBlocks(nodes: PMNodeJson[]): string[]`, `serializeDoc(doc: PMNodeJson): string`
  - `frontend/src/ipc.ts`: `Backend` interface + `createMemoryBackend()` (for Vitest/Playwright) + `createTauriBackend()` (`ipc-tauri.ts`)
  - `frontend/src/chrome/App.tsx`: Exact Typora 1 DOM chrome (`#typora-sidebar` with `Files` | `Outline`, `<content><div id="write"></div><div id="typora-source"></div></content>`, `footer.ty-footer` with `#sidebar-btn` `<`, `#toggle-sourceview-btn` `</>`, `#footer-word-count` `0 Words`) — zero top button toolbar, zero split preview iframe
  - `frontend/vite.config.ts`: POSIX-safe `vendorFile(url)` and `walkPosix(dir)` exporting `/vendor/mathjax/...` and `/vendor/@mathjax/mathjax-newcm-font/...` into `../web`

- [ ] **Step 1: Scaffold `frontend/package.json` and install dependencies**

Configure `frontend/package.json` with scripts:
- `wasm`: builds `jotter-md` (`--features wasm --target wasm32-unknown-unknown --release`) and runs `wasm-bindgen` (resolving `wasm-bindgen` from `PATH` or `WASM_BINDGEN_BIN`) into `src/md/pkg`.
- `build`: `tsc --noEmit && vite build` (outputting to `../web`).
- `test`: `vitest run`.
- `test:e2e`: `playwright test`.

Dependencies: `solid-js`, `prosemirror-{commands,dropcursor,gapcursor,history,inputrules,keymap,model,schema-list,state,transform,view}`, `codemirror@5.65.21`, `mathjax@4.1.3`, `@mathjax/mathjax-newcm-font@4.1.3`, `mermaid`, `flowchart.js`, `raphael`, `dompurify`, `@tauri-apps/api`, `@tauri-apps/plugin-dialog`.
DevDependencies: `vite`, `vite-plugin-solid`, `typescript`, `vitest`, `jsdom`, `@playwright/test`, `@axe-core/playwright`.

Run `pnpm install` inside `frontend/`.

- [ ] **Step 2: Write failing Windows POSIX vendor-path & Typora 1 chrome layout tests**

Write `frontend/tests/vendor-posix.test.ts`:
- `vendorFile_resolves_mathjax_with_posix_slashes_on_windows`: tests `/vendor/mathjax/tex-svg.js`, `/vendor/mathjax/input/tex/textmacros/textmacros.js`, and `/vendor/@mathjax/mathjax-newcm-font/svg/dynamic/a.js` return real existing `.js` paths; tests `/vendor/mathjax/../../package.json` returns `null`.
- `walkPosix_emits_forward_slash_relative_paths`: verifies bundle asset keys never contain `\\` on Windows.

Write `frontend/tests/chrome-layout.test.tsx`:
- `renders_typora1_single_pane_chrome_without_toolbar_or_preview_iframe`: mounts `App` in jsdom; asserts `#typora-sidebar` has `Files` and `Outline` tabs, `#write` and `#typora-source` exist inside `<content>`, `footer.ty-footer` has `#sidebar-btn`, `#toggle-sourceview-btn` (`</>`), and word count (`0 Words`), and asserts `document.querySelector('#toolbar') === null` and `document.querySelector('iframe#preview') === null`.

- [ ] **Step 3: Run Vitest to verify tests fail**

Run: `pnpm --dir frontend test`
Expected: FAIL (missing modules).

- [ ] **Step 4: Implement Vite POSIX vendor plugin, WASM bridge, IPC adapters, Typora 1 chrome, Preferences/About pages, and default clean-room themes**

- Export `vendorFile` and `walkPosix` from `frontend/src/vendor-plugin.ts` (used by `frontend/vite.config.ts`) using `path.posix.normalize` and `.replace(/\\/g, "/")`.
- Implement `frontend/src/md.ts`, `ipc.ts`, `ipc-tauri.ts` (including global `securitypolicyviolation` listener forwarding blocked remote URLs to `report_blocked_resource`).
- Adapt reviewed Apache-2.0 chrome components from `marpora/web/src/chrome/*` (`App.tsx`, `Sidebar.tsx`, `WordCount.tsx`, `SearchPanel.tsx`, `TableDialog.tsx`, `QuickOpen.tsx`, `store.ts`, `search.ts`, `library.ts`) — strictly omitting `AiChat`, `InlineAi`, `AgentSuggestion`, `Presenter`, and `SlidePreview`.
- Style `Sidebar.tsx` and `footer.ty-footer` in `base.css` and `jotter-light.css` / `jotter-dark.css` to match Shawon's Windows Typora 1 screenshot (`Files` / `Outline` top tabs with active bottom indicator, `<` and `</>` footer buttons bottom-left, `0 Words` bottom-right).
- Build `frontend/src/prefs/Preferences.tsx` (Appearance, Theme selector, Themes folder picker, Markdown flavor toggles, `autoNumberMath`, `Allow remote resources`, `Allow YAML export settings`) and `frontend/src/about/About.tsx` (App version + Apache-2.0 / Marpora attribution).

- [ ] **Step 5: Run Vitest, TypeScript check, WASM build, and Vite production build**

Run: `pnpm --dir frontend test`
Expected: PASS.

Run: `pnpm --dir frontend wasm && pnpm --dir frontend build`
Expected: Exit code 0; `web/index.html`, `web/preferences.html`, `web/about.html`, `web/export-render.html`, and `web/vendor/mathjax/tex-svg.js` all emitted cleanly.

- [ ] **Step 6: Commit frontend foundation & Typora 1 chrome**

```powershell
git add frontend web
git commit -m "feat(frontend): rebuild Typora 1 single-pane chrome, WASM bridge, and POSIX MathJax vendor plugin"
```

---

### Task 7: ProseMirror WYSIWYG Editor, Inline Reveal, Tables, Fences, & Source Mode

**Files:**
- Create: `frontend/src/cm.ts`
- Create: `frontend/src/editor/{schema.ts,editor.ts,sync.ts,blockwise.ts,reveal.ts,inputrules.ts,keymap.ts,commands.ts,editing.ts,navigation.ts,clipboard.ts,table.ts,tasks.ts,fence.ts,frontmatter.ts,html.ts,alert.ts,links.ts,imagetools.ts,focus.ts,readonly.ts,whitespace.ts,search.ts,contextmenu.ts,nodeviews.ts}`
- Create: `frontend/src/chrome/source.ts`
- Modify: `frontend/src/main.tsx`, `frontend/src/styles/base.css`
- Test: `frontend/tests/blockwise.test.ts`, `frontend/tests/editor-commands.test.ts`, `frontend/e2e/editor.spec.ts`

**Interfaces:**
- Consumes: `frontend/src/md.ts`, `frontend/src/ipc.ts`, `frontend/src/chrome/App.tsx`
- Produces:
  - `frontend/src/editor/schema.ts`: ProseMirror `schema` with exact `MARK_ORDER` matching `crates/md/src/pm.rs`, emitting Typora 1 DOM elements/classes (`h1..h6`, `blockquote`, `ul.task-list`, `li.task-list-item`, `pre.md-fences`, `table`, `pre.md-meta-block`, `.md-alert`, `.md-toc`, `.md-footnote`, `mark`, `sup`, `sub`)
  - `frontend/src/editor/editor.ts`: `createEditor(mount: HTMLElement, opts: EditorOpts): EditorHandle` (`view`, `loadDoc`, `applyRemotePatch`, `setMode`, `toggleFocus`, `toggleTypewriter`, `setReadOnly`, `execCommand`, `destroy`)
  - `frontend/src/chrome/source.ts`: `createSourceEditor(mount: HTMLElement, opts): SourceHandle` (CodeMirror 5 `.CodeMirror` source mode sharing canonical bytes with Rust `Document`)

- [ ] **Step 1: Write failing unit & Playwright E2E tests (including Review Focus #5 IME & emoji)**

Write `frontend/tests/blockwise.test.ts` testing block-level diff/patch emission (editing paragraph 2 of 5 emits `Patch { start: 2, delete: 1, insert: [...] }` without touching blocks 0, 1, 3, 4).

Write `frontend/e2e/editor.spec.ts` (Windows `Control` shortcuts + `selectionchange` settle helper) covering:
- `inline_markers_hide_outside_caret_and_reveal_inside`: typing `**bold**` renders `<strong>bold</strong>` without visible `**`; moving caret inside reveals `**` markers; leaving hides them again.
- `block_shortcuts_and_input_rules`: `# ` heading, `> ` quote, `- [ ] ` task item (verifying `li.task-list-item` and clickable checkbox), `Ctrl+1..6`, `Ctrl+B/I/E`, undo/redo.
- `table_navigation_and_editing`: inserting a table via dialog/menu, navigating cells with `Tab`/`Shift+Tab`, adding row/column, verifying valid GFM pipe table serialized back.
- `source_mode_toggle_preserves_canonical_bytes`: toggles `</>` (`Ctrl+/`), verifies `#typora-source .CodeMirror` is visible and `#write` hidden, edits Markdown directly, toggles back to WYSIWYG, and verifies canonical bytes match.
- `cdp_ime_composition_and_zwj_emoji_navigation` (Review Focus #5): uses Playwright CDP `Input.imeSetComposition` (`"nihao"` → `"你好"`) inside a `**bold**` span and verifies resulting Markdown is `**bold你好**` without duplication; inserts `a👨‍👩‍👧‍👦b` and presses `ArrowLeft` / `ArrowRight` verifying caret moves across the full grapheme cluster without splitting surrogate pairs.
- `find_replace_focus_typewriter_and_readonly`: verifies `Ctrl+F` floating panel paints above `#write` and highlights matches, Focus Mode adds `.on-focus-mode`, Typewriter Mode centers active block, Read-Only blocks edits.

- [ ] **Step 2: Run unit and E2E tests to verify failure**

Run: `pnpm --dir frontend test && pnpm --dir frontend test:e2e -- editor.spec.ts`
Expected: FAIL (editor modules not yet implemented).

- [ ] **Step 3: Implement ProseMirror WYSIWYG modules & CodeMirror 5 source mode**

Adapt reviewed Apache-2.0 modules from `marpora/web/src/editor/*`, `marpora/web/src/cm.ts`, and `marpora/web/src/chrome/source.ts` (stripping all AI/agent/Marp code):
- Ensure `ul` containing task items gets `task-list` class (closing the Spike 002 `ul-list` vs `task-list` gap).
- Ensure native menu events (`menu:format:*`, `menu:paragraph:*`, `menu:edit:*`, `menu:view:*`) wire directly to ProseMirror commands and `App.tsx` UI state.
- Ensure smart paste converts clipboard HTML cleanly and `Ctrl+Shift+V` pastes plain text.
- Ensure `src/main.tsx` wires `EditorHandle`, `SourceHandle`, `Sidebar` outline live updates, `WordCount`, and `Backend` IPC cleanly.

- [ ] **Step 4: Run Vitest, TypeScript check, production build, and Playwright E2E**

Run: `pnpm --dir frontend test && pnpm --dir frontend build && pnpm --dir frontend test:e2e -- editor.spec.ts`
Expected: PASS with zero page errors and zero lingering Vite/browser processes.

- [ ] **Step 5: Commit ProseMirror WYSIWYG editor & Source Mode**

```powershell
git add frontend web
git commit -m "feat(editor): add ProseMirror Typora 1 WYSIWYG editor, inline reveal, tables, and CodeMirror 5 source mode"
```

---

### Task 8: Live MathJax 4 LaTeX, Diagrams, & Isolated Export SVG Bridge

**Files:**
- Create: `frontend/src/math.ts`, `frontend/src/diagram.ts`, `frontend/src/export-render.ts`
- Create: `frontend/src/editor/{mathblock.ts,mathinline.ts,diagramview.ts}`
- Modify: `frontend/src/editor/{nodeviews.ts,schema.ts,inputrules.ts}`, `frontend/export-render.html`, `src/export_bridge.rs`
- Test: `frontend/e2e/math-diagrams.spec.ts`, `tests/export_math_integration.rs`

**Interfaces:**
- Consumes: `/vendor/mathjax/tex-svg.js`, `/vendor/@mathjax/mathjax-newcm-font/...`, `mermaid`, `flowchart.js`, `dompurify`, `ExportService::collect_renderables`
- Produces:
  - `frontend/src/math.ts`: `hasMath(md, inline)`, `setMathOptions({ autoNumber })`, `renderTexToSvg(tex: string, display: boolean, container?: Element): Promise<HTMLElement>` (with Typora iTeX macros + `ui/safe`)
  - `frontend/src/diagram.ts`: `renderDiagramToSvg(kind: "mermaid" | "flow", source: string): Promise<string>`
  - `frontend/src/editor/{mathinline.ts,mathblock.ts,diagramview.ts}`: ProseMirror NodeViews for live inline `$...$` (floating preview tooltip while editing), display `$$...$$` / `` ```math `` (CodeMirror TeX editor + live preview), and Mermaid/flowchart.js diagrams
  - `frontend/src/export-render.ts`: isolated offscreen page listening for `export:render-request` (`{ id, math, diagrams }`), rendering raw TeX/diagram strings via `math.ts` + `diagram.ts`, sanitizing via `DOMPurify`, and calling `export_render_complete`

- [ ] **Step 1: Write failing Playwright E2E tests for live MathJax 4, `ui/safe`, and diagrams**

Write `frontend/e2e/math-diagrams.spec.ts`:
- `vendor_mathjax_serves_javascript_on_windows`: requests `/vendor/mathjax/tex-svg.js` via `page.request.get`, asserts HTTP 200 and `content-type` includes `javascript`.
- `inline_and_display_math_render_svg_and_edit_live`: loads `# Math\n\nInline $E = mc^2$ and $\\R^n$.\n\n$$\n\\int_0^1 x^2\\,dx = \\frac{1}{3}\n$$`; waits for MathJax; asserts `.md-inline-math svg` and `.md-math-block svg` render with non-zero bounding boxes; clicks display math block to open TeX editor, edits formula to `\sum_{i=1}^n i`, blurs, and asserts SVG updates and serialized Markdown contains `\sum_{i=1}^n i`.
- `mathjax_ui_safe_blocks_javascript_href` (Review Focus #3): loads `$$\href{javascript:alert(1)}{click}$$`; asserts rendered SVG contains no `javascript:` href attribute.
- `mermaid_diagram_renders_svg_and_supports_click_to_edit`: loads a `mermaid` fence, asserts `.md-diagram-panel svg` renders with non-zero dimensions and clicking opens editable source.

Write `tests/export_math_integration.rs`:
- `export_bridge_assembles_sanitized_svgs_for_html_export`: drives `export_bridge::build_svg_map_from_payload` with raw math/diagram render payloads (including an unsafe `<script>` fragment) and asserts `ExportService::export_html_with_renderer` emits clean standalone HTML containing the `<svg>` elements with zero `<script>` tags and leaves the source `Document` untouched.

- [ ] **Step 2: Run E2E test to verify failure**

Run: `pnpm --dir frontend test:e2e -- math-diagrams.spec.ts`
Expected: FAIL (math/diagram modules not implemented).

- [ ] **Step 3: Implement `math.ts`, `diagram.ts`, NodeViews, and `export-render.ts`**

- Adapt reviewed Apache-2.0 `marpora/web/src/math.ts`, `diagram.ts`, `editor/mathblock.ts`, `editor/mathinline.ts`, and `editor/diagramview.ts`.
- Wire `math_inline`, `math_block`, and `diagram` NodeViews in `editor/nodeviews.ts`, plus `$$` + Enter and `$...$` input rules.
- Implement `frontend/src/export-render.ts` and finish `src/export_bridge.rs` (`TauriSvgRenderer`) so `File → Export → HTML / PDF / Image` collects renderables via `ExportService::collect_renderables`, renders static SVGs in the isolated `export-render.html` hidden WebView (never touching the live editor DOM), passes the resulting `MapSvgRenderer` to `ExportService`, and closes the hidden WebView immediately.

- [ ] **Step 4: Run Playwright math/diagram tests, rebuild frontend, and run Rust tests**

Run: `pnpm --dir frontend build && pnpm --dir frontend test:e2e -- math-diagrams.spec.ts && cargo test --workspace`
Expected: PASS (all MathJax SVG, Typora macro, `ui/safe`, Mermaid, and Rust export tests pass).

- [ ] **Step 5: Commit MathJax 4, diagrams, and export SVG bridge**

```powershell
git add frontend web src/export_bridge.rs src/commands.rs
git commit -m "feat(math,diagrams): add live MathJax 4 LaTeX, diagram views, and isolated export SVG bridge"
```

---

### Task 9: Unmodified Typora 1 Theme Loading, 12-Theme Corpus Audit, & Windows Host Gate

**Files:**
- Modify: `frontend/src/chrome/theme.ts`, `frontend/src/styles/base.css`, `src/menu.rs`, `src/commands.rs`
- Create: `frontend/e2e/themes-corpus.spec.ts`
- Modify: `tests/host-native-uia.ps1`, `docs/FEATURE_INVENTORY.md`, `README.md`, `DEPENDENCIES.md`, `NOTICE`
- Output (curated reports): `docs/evidence/theme-corpus-report.json`

**Interfaces:**
- Consumes: `jotter-theme://` custom protocol (Task 5), `ThemeService` cascade (`base.css` → `<theme>.css` → `base.user.css` → `<theme>.user.css`), synthetic fixture + 12-theme corpus in `C:\Users\Shawon\Projects\typora-rust-spikes\spikes\002-theme-compat\staged-themes` (read-only test input; never copied into repo)
- Produces:
  - `frontend/src/chrome/theme.ts`: `applyTheme(backend, id)` mounting `<link rel="stylesheet">` tags in exact Typora 1 cascade order (`#theme-css`, `#theme-base-user-css`, `#theme-user-css`) with ZERO CSS rewriting, triggering diagram redraw on stylesheet `load`
  - Individual per-theme audit report (`docs/evidence/theme-corpus-report.json`) for all 12 themes at 1200×900 (100%, 150%, 200% DPI)
  - Passing Windows native host UIA + pixel + input + process-cleanup gate

- [ ] **Step 1: Write failing theme cascade & 12-theme corpus Playwright test**

Write `frontend/e2e/themes-corpus.spec.ts`:
- `applies_typora1_cascade_order_without_rewriting_css`: verifies `<link>` stylesheet order in `document.head` is `base.css` → theme → `base.user.css` → `{theme}.user.css`, verifies computed styles reflect `{theme}.user.css` overriding `base.user.css` overriding theme CSS, and asserts zero inline `<style>` CSS-rewriting injection was used.
- `audits_12_theme_corpus_individually`: when `JOTTER_THEME_CORPUS_DIR` is set, loads each of the 12 themes (`github`, `night`, `newsprint`, `pixyll`, `whitey`, `solarized-light`, `solarized-dark`, `dropbox`, `han`, `barfi`, `formal-light-pro`, `formal-dark-pro`) unmodified at 1200×900 across deviceScaleFactor `1`, `1.5`, and `2`, verifies distinct computed styles (`body` background, `#write` font/color, `#typora-sidebar` background, Pixyll `.CodeMirror` source mode heading/cursor color `rgb(66, 139, 202)`), verifies remote URLs (e.g. Barfi Google Fonts) are blocked and logged, and writes individual per-theme JSON entries to `docs/evidence/theme-corpus-report.json` (never averaging away failures).

- [ ] **Step 2: Run theme test to verify failure / identify DOM gaps**

Run: `$env:JOTTER_THEME_CORPUS_DIR="C:\Users\Shawon\Projects\typora-rust-spikes\spikes\002-theme-compat\staged-themes"; pnpm --dir frontend test:e2e -- themes-corpus.spec.ts`
Expected: FAIL initially until `theme.ts` link cascade and any remaining high-impact Typora 1 DOM selectors in `base.css` / `Sidebar.tsx` / `editor/` are wired.

- [ ] **Step 3: Implement unmodified `<link>` theme cascade in `theme.ts` and close high-impact DOM mismatches**

- Wire `frontend/src/chrome/theme.ts` to mount `<link rel="stylesheet">` tags pointing to `http://jotter-theme.localhost/...` (and bundled `/themes/jotter-light.css` or `/themes/jotter-dark.css` for built-in fallback themes) in strict Typora 1 order.
- Close any DOM class/ID mismatches surfaced by the 12-theme corpus run (e.g., `#typora-sidebar`, `.ty-footer`, `.md-fences`, `.task-list`, `.CodeMirror` source mode, focus/typewriter body classes) without rewriting any theme CSS.
- Update `tests/host-native-uia.ps1` to verify the rebuilt Tauri 2 Windows binary:
  1. Launch `target/debug/jotter.exe` with a synthetic fixture.
  2. Click native OS menus (`File`, `Edit`, `Paragraph`, `Format`, `View`, `Themes`, `Help`) and verify Preferences and About top-level windows paint visibly above the main window and close cleanly.
  3. Verify `File → New` opens a second window (multi-window Typora 1 flow) and both windows close cleanly.
  4. Verify zero `jotter.exe` or orphaned WebView2/Edge child processes remain after exit.

- [ ] **Step 4: Run full verification suite (Rust + Frontend unit + Playwright E2E + 12-theme corpus + Windows native UIA host gate)**

Run:
```powershell
pnpm --dir frontend test
pnpm --dir frontend wasm
pnpm --dir frontend build
cargo clippy --workspace --all-targets
cargo test --workspace
cargo build -p jotter
$env:JOTTER_THEME_CORPUS_DIR="C:\Users\Shawon\Projects\typora-rust-spikes\spikes\002-theme-compat\staged-themes"
pnpm --dir frontend test:e2e
powershell -ExecutionPolicy Bypass -File tests/host-native-uia.ps1
```
Expected: ALL suites PASS; `docs/evidence/theme-corpus-report.json` records all 12 themes individually; zero orphaned processes or listening test ports remain.

- [ ] **Step 5: Update honest documentation & commit**

Update `docs/FEATURE_INVENTORY.md`, `README.md`, `DEPENDENCIES.md`, and `NOTICE`:
- Mark verified implemented features honestly as `candidate-only` (explicitly noting which items still need Shawon's approved Typora 1 reference captures to advance to `reference-captured` / `parity-tested`).
- Confirm zero proprietary Typora assets or personal files exist in the repository (`git status`, file check).

```powershell
git add frontend web src tests/host-native-uia.ps1 docs/FEATURE_INVENTORY.md docs/evidence/theme-corpus-report.json README.md DEPENDENCIES.md NOTICE
git commit -m "feat(themes,host): add unmodified Typora 1 theme cascade, 12-theme audit, and Windows host gate"
```
