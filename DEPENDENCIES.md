# Dependency inventory

Status date: 2026-12-20
Workspace license: Apache-2.0 (see `LICENSE`, `LICENSE-APACHE`, and `NOTICE`).

Only crates.io dependencies, npm packages, and Apache-2.0 / compatible
open-source modules recorded in `NOTICE` are used. No Typora application code,
compiled resources, built-in themes, fonts, or installers are dependencies.

## Adapted open-source modules (Apache-2.0)

Adapted from Marpora (Copyright 2026 Mohammad Askari,
`https://github.com/farvisun/marpora`, commit
`0c33b171d59484fd9e15a36aabf391772c3cdcd0`, Apache-2.0):

| Target module | Status | Attribution & obligations |
|---|---|---|
| `crates/md` | Adapted | Preserve Apache-2.0 copyright & `NOTICE` (§4(d)) |
| `crates/document-core` | Adapted | Preserve Apache-2.0 copyright & `NOTICE` (§4(d)) |
| `frontend/` (editor, chrome, math, diagrams, default themes) | Adapted | Preserve Apache-2.0 copyright & `NOTICE` (§4(d)) |

## Direct Rust dependencies

| Crate | Version | License | Purpose | Obligations |
|---|---|---|---|---|
| comrak | 0.59 | BSD-2-Clause | Markdown parsing and rendering | Preserve copyright/license notice in redistribution |
| wasm-bindgen | =0.2.129 | MIT OR Apache-2.0 | Optional WASM bridge (`jotter-md/wasm`) | Preserve notices |
| base64 | 0.22 | MIT OR Apache-2.0 | Data-URI embedding for standalone export | Preserve notices |
| emojis | 0.6 | MIT OR Apache-2.0 | Emoji shortcode rendering in `export-service` | Preserve notices |
| serde | 1.x | MIT OR Apache-2.0 | IPC/settings serialization | Preserve notices |
| serde_json | 1.x | MIT OR Apache-2.0 | IPC/settings JSON | Preserve notices |
| sha2 | 0.10 | MIT OR Apache-2.0 | Content fingerprints for external-change detection | Preserve notices |
| tauri | 2.9.5 | Apache-2.0 OR MIT | Native shell, windows, menus, WebView | Preserve notices |
| tauri-build | 2.x | Apache-2.0 OR MIT | Build-time code generation | Preserve notices |
| rfd | 0.15 | MIT | Native open/save/folder dialogs | Preserve notices |
| thiserror | 2.x | MIT OR Apache-2.0 | Error types | Preserve notices |
| unicode-width | 0.2.3 | MIT OR Apache-2.0 | Unicode display width calculations | Preserve notices |
| tempfile | 3.x | MIT OR Apache-2.0 | Isolated temporary directories (also used in `export-service`) | Preserve notices |

## Rust development dependencies

| Crate | Version | License | Purpose |
|---|---|---|---|
| proptest | 1.x | MIT OR Apache-2.0 | Property-based testing |
| lopdf | 0.34 | MIT | PDF structure verification in export tests |
| tempfile | 3.x | MIT OR Apache-2.0 | Isolated synthetic test directories |

## Frontend runtime dependencies (`frontend/package.json`)

| Package | Version | License | Purpose |
|---|---|---|---|
| `@mathjax/mathjax-newcm-font` | 4.1.3 | Apache-2.0 | Local MathJax 4 font package |
| `@tauri-apps/api` | ^2.12.4 | Apache-2.0 OR MIT | Tauri IPC client bindings |
| `codemirror` | 5.65.21 | MIT | Source Code Mode & code-fence highlighting |
| `dompurify` | 3.4.17 | MPL-2.0 OR Apache-2.0 | HTML/SVG sanitization |
| `flowchart.js` | 1.18.1 | MIT | Flowchart diagram rendering |
| `lodash` | 4.18.1 | MIT | `flowchart.js` dependency |
| `mathjax` | 4.1.3 | Apache-2.0 | Live LaTeX SVG rendering (`ui/safe`) |
| `mermaid` | 12.2.0 | MIT | Mermaid diagram rendering |
| `prosemirror-commands` / `dropcursor` / `gapcursor` / `history` / `inputrules` / `keymap` / `model` / `schema-list` / `state` / `transform` / `view` | see `frontend/package.json` | MIT | Single-pane WYSIWYG editor |
| `raphael` | 2.3.0 | MIT | `flowchart.js` SVG dependency |
| `solid-js` | ^1.9.17 | MIT | Chrome, sidebar, dialogs UI |

## Frontend development dependencies

- `@axe-core/playwright`, `@playwright/test`, `playwright`, `vitest`, `jsdom`,
  `typescript`, `vite`, `vite-plugin-solid`, `@types/node`.

## Review rules

- Run `cargo metadata` and a fresh advisory audit before any release.
- Do not add a dependency without recording it here.
- Imported or adapted source modules must keep their original LICENSE/NOTICE
  files and be listed in `NOTICE`.
- No reference clone or external theme corpus is a build dependency.
