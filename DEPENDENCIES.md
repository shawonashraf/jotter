# Dependency inventory

Status date: 2026-12-20
Workspace license: Apache-2.0 (see `LICENSE`, `LICENSE-APACHE`, and `NOTICE`).

Only crates.io dependencies and Apache-2.0 / compatible open-source modules
recorded in `NOTICE` are used. No Typora application code, compiled resources,
built-in themes, fonts, or installers are dependencies.

## Adapted open-source modules (Apache-2.0)

Adapted from Marpora (Copyright 2026 Mohammad Askari,
`https://github.com/farvisun/marpora`, commit
`0c33b171d59484fd9e15a36aabf391772c3cdcd0`, Apache-2.0):

| Target module | Status | Attribution & obligations |
|---|---|---|
| `crates/md` | Planned (Task 2) | Preserve Apache-2.0 copyright & `NOTICE` (§4(d)) |
| `crates/document-core` | Planned (Task 3) | Preserve Apache-2.0 copyright & `NOTICE` (§4(d)) |
| `frontend/` (editor, chrome, math, themes) | Planned (Tasks 6–8) | Preserve Apache-2.0 copyright & `NOTICE` (§4(d)) |

## Direct dependencies

| Crate | Version | License | Purpose | Obligations |
|---|---|---|---|---|
| comrak | 0.31 (upgrading to 0.59 in Task 2/4) | BSD-2-Clause | Markdown parsing and rendering | Preserve copyright/license notice in redistribution |
| base64 | 0.22 | MIT OR Apache-2.0 | Data-URI embedding for standalone export | Preserve notices |
| serde | 1.x | MIT OR Apache-2.0 | IPC/settings serialization | Preserve notices |
| serde_json | 1.x | MIT OR Apache-2.0 | IPC/settings JSON | Preserve notices |
| sha2 | 0.10 | MIT OR Apache-2.0 | Content fingerprints for external-change detection | Preserve notices |
| tauri | 2.x (resolved 2.13.1) | Apache-2.0 OR MIT | Native shell, windows, menus, WebView | Preserve notices |
| tauri-build | 2.x (resolved 2.8.1) | Apache-2.0 OR MIT | Build-time code generation | Preserve notices |
| rfd | 0.15 | MIT | Native open/save/folder dialogs | Preserve notices |
| thiserror | 2.x | MIT OR Apache-2.0 | Error types | Preserve notices |
| unicode-width | 0.2.3 | MIT OR Apache-2.0 | Unicode display width calculations | Preserve notices |

## Development dependencies

| Crate | Version | License | Purpose |
|---|---|---|---|
| proptest | 1.x | MIT OR Apache-2.0 | Property-based testing |
| tempfile | 3.x | MIT OR Apache-2.0 | Isolated synthetic test directories |

## Review rules

- Run `cargo metadata` and a fresh advisory audit before any release.
- Do not add a dependency without recording it here.
- Imported or adapted source modules must keep their original LICENSE/NOTICE
  files and be listed in `NOTICE`.
- No reference clone is a build dependency.
