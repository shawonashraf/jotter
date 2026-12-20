# jotter feature inventory

Status vocabulary:

- `unimplemented`: no code or only a stub.
- `candidate-only`: implemented and tested against synthetic fixtures (or
  runtime user themes), with no approved Typora 1 reference capture or
  differential parity test.
- `reference-captured`: an approved Typora 1 capture exists.
- `parity-tested`: a differential test passes against the approved capture.

No feature is `parity-tested` at this time. Shawon's approved Typora 1
reference captures are required before marking any feature
`reference-captured` or `parity-tested`. Candidate tests never imply Typora
parity.

| Area | Feature | Status | Evidence / notes |
|---|---|---|---|
| Files | Open / save / save-as | candidate-only | `file-service` + native `rfd` dialogs + `src/commands.rs` |
| Files | Atomic writes | candidate-only | Temp + sync + rename; failure-injection tests in `file-service` |
| Files | External-change detection | candidate-only | Content-hash stamps; conflict/deleted results; BOM reload version test in `tests/multi_window.rs` |
| Files | Recent files | candidate-only | Deduplicated, capped, JSON persistence; synchronized across all document window menus via `MenuRegistry` |
| Files | File tree / deleted-file handling | candidate-only | Workspace tree listing in `file-service` + collapsible `#typora-sidebar` Files tab |
| Files | Byte-preserving document model | candidate-only | `document-core` (8 tests) + `jotter-md` (`comrak 0.59`, 18 roundtrip/proptest tests) |
| Editing | Inline mark hiding/revealing | candidate-only | Playwright `inline_markers_hide_outside_caret_and_reveal_inside` (`frontend/e2e/editor.spec.ts`) |
| Editing | Block shortcuts & input rules | candidate-only | Playwright `block_shortcuts_and_input_rules` (`# `, `Ctrl+1..6`, `> `, `- [ ] `, `Ctrl+B/I/E`) |
| Editing | Tables / tasks / quotes / lists / fences | candidate-only | Playwright `table_navigation_and_editing` + Vitest `editor-commands.test.ts` (8 tests) |
| Editing | Undo / redo | candidate-only | ProseMirror history & CodeMirror source history; covered by `editor.spec.ts` |
| Editing | IME composition | candidate-only | Playwright `cdp_ime_composition_and_zwj_emoji_navigation` (`Input.imeSetComposition` + `Input.insertText`) |
| Editing | Grapheme-safe movement | candidate-only | Playwright ZWJ emoji navigation test in `editor.spec.ts` |
| Editing | Clipboard / smart paste | candidate-only | `frontend/src/editor/clipboard.ts`; needs reference paste captures |
| Editing | Source mode (`Ctrl+/`) | candidate-only | CodeMirror 5 `#typora-source` sharing canonical bytes; Playwright `source_mode_toggle_preserves_canonical_bytes` |
| Editing | Find / replace (`Ctrl+F` / `Ctrl+H`) | candidate-only | Playwright `find_replace_focus_typewriter_and_readonly` |
| Editing | Read-only / focus / typewriter | candidate-only | `F8`, `F9`, and read-only lock tested in `editor.spec.ts`; synced per window via `MenuRegistry` |
| Structures | Front matter / raw HTML / footnotes / tables / fences | candidate-only | Exact source spans in `jotter-md` & `document-core` |
| Math & Diagrams | Inline & display LaTeX (`$...$`, `$$...$$`) | candidate-only | MathJax 4 SVG (`ui/safe`); Playwright `inline_and_display_math_render_svg_and_edit_live`, `mathjax_ui_safe_blocks_javascript_href` |
| Math & Diagrams | Mermaid & `flowchart.js` diagrams | candidate-only | `diagramview.ts` (`content`-scoped `IntersectionObserver` fix); Playwright `mermaid_diagram_renders_svg_and_supports_click_to_edit` |
| Extensions | Alerts / TOC / highlight / super / subscript | candidate-only | `jotter-md` flavor flags + ProseMirror nodes/marks + `export-service` tests |
| Writing aids | Word count / outline / status bar | candidate-only | `Sidebar.tsx` Outline tab + `WordCount.tsx` CJK-aware counts; `chrome-layout.test.tsx` |
| Appearance | Unmodified Typora 1 CSS runtime loading | candidate-only | `jotter-theme://` serves original bytes (`tests/protocols.rs`); 12-theme corpus audit (`12/12` pass, `12` distinct signatures across DPR `1`/`1.5`/`2`) in `docs/evidence/theme-corpus-report.json` |
| Appearance | User CSS cascade order | candidate-only | `base.css` → `#theme-css` → `#theme-base-user-css` → `#theme-user-css`; zero inline rewriting `<style>` tags; Playwright `applies_typora1_cascade_order_without_rewriting_css` |
| Appearance | Light / dark / auto & bundled defaults | candidate-only | Clean-room `jotter-light` / `jotter-dark` + `ThemeService` (`9` tests) |
| Appearance | Remote resource blocking in CSS | candidate-only | Default CSP blocks remote hosts (`barfi` Google Fonts blocked & recorded in `theme-corpus-report.json`); `blocked_resource_log_records_csp_violations`. `Allow remote resources` applies immediately to standalone exports; WebView2 live-editor CSP is applied globally from `tauri.conf.json` at startup (no native COM hooks), so live-editor CSP changes take effect on next app launch. |
| Windowing | 7 native OS menus & per-window `HMENU` | candidate-only | `MenuRegistry` (`File`, `Edit`, `Paragraph`, `Format`, `View`, `Themes`, `Help`); all 7 verified open in `tests/host-native-uia.ps1` |
| Windowing | Multi-window flow, Preferences, About, clean exit | candidate-only | `tests/host-native-uia.ps1` verified `Preferences`, `About`, `File → New` second window, closing secondary window without losing main menu bar, and `File → Exit` with exit code `0` and zero orphaned processes |
| Windowing | Window-scoped asset protocol | candidate-only | `jotter-asset://` caller-label verification & sensitive-path blocking (`tests/protocols.rs`, 4 tests) |
| Windowing | IPC validation | candidate-only | Versioned schema, 1 MiB limit, path allowlist, duplicate-id suppression (`jotter-ipc`, 16 tests) |
| Windowing | DPI scaling | candidate-only | Playwright 12-theme corpus audited at 1200×900 across DPR `1`, `1.5`, and `2` with zero horizontal overflow; native multi-monitor DPI capture still pending |
| Export | Themed HTML / HTML without styles | candidate-only | Dedicated renderer + `StaticSvgRenderer` (`jotter-export-service` + `tests/export_math_integration.rs`) |
| Export | PDF / PNG export | candidate-only | `export-service` PDF/PNG tests (with `lopdf` verification) + `export-render.html` bridge |
| Export | YAML export settings opt-in & sanitization | candidate-only | Disabled by default; local data-URI embedding; scripts/handlers stripped and recorded |
| Later formats | Pandoc / Word / RTF / LaTeX | unimplemented | Feature-flagged placeholder (`pandoc = []`) |
| Quality | Full performance / accessibility / installer audit | unimplemented | Needs release profiling, `@axe-core/playwright` run, and advisory/installer audit |

## Verification snapshot (2026-12-20)

- `pnpm --dir frontend test`: 5 files, 17 passed
- `pnpm --dir frontend wasm` & `pnpm --dir frontend build`: passed (`tsc --noEmit` + Vite 8 build)
- `cargo +stable clippy --workspace --all-targets --offline`: passed (zero crate warnings; 1 workspace manifest notice on unused `repository` field)
- `cargo test --workspace --offline`: 116 passed, 0 failed, 0 ignored
- `cargo build -p jotter --offline`: passed
- `pnpm --dir frontend test:e2e` (with `JOTTER_THEME_CORPUS_DIR`): 12 passed, 0 failed
- `powershell -ExecutionPolicy Bypass -File tests/host-native-uia.ps1`: passed (all 7 native menus, Preferences & About top-level windows, `File → New` second window, clean exit code 0, zero orphans)

## Reference captures

None approved yet. Ask Shawon for Typora 1 captures before marking any feature
`reference-captured` or `parity-tested`.
