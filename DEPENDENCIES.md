# Dependency inventory

Status date: 2026-12-19

Only crates.io dependencies are used. No Typora application code, compiled
resources, built-in themes, fonts, or installers are dependencies.

## Direct dependencies

| Crate | Version | License | Purpose | Obligations |
|---|---|---|---|---|
| comrak | 0.31 | BSD-2-Clause | Markdown rendering for dedicated export | Preserve copyright/license notice in redistribution |
| base64 | 0.22 | MIT OR Apache-2.0 | Data-URI embedding for standalone export | Preserve notices |
| serde | 1.x | MIT OR Apache-2.0 | IPC/settings serialization | Preserve notices |
| serde_json | 1.x | MIT OR Apache-2.0 | IPC/settings JSON | Preserve notices |
| sha2 | 0.10 | MIT OR Apache-2.0 | Content fingerprints for external-change detection | Preserve notices |
| tauri | 2.x (resolved 2.13.1) | Apache-2.0 OR MIT | Native shell, windows, menus, WebView | Preserve notices |
| tauri-build | 2.x (resolved 2.8.1) | Apache-2.0 OR MIT | Build-time code generation | Preserve notices |
| rfd | 0.15 | MIT | Native open/save/folder dialogs | Preserve notices |
| thiserror | 2.x | MIT OR Apache-2.0 | Error types | Preserve notices |

## Development dependencies

| Crate | Version | License | Purpose |
|---|---|---|---|
| tempfile | 3.x | MIT OR Apache-2.0 | Isolated synthetic test directories |

## Review rules

- Run `cargo metadata` and a fresh advisory audit before any release.
- Do not add a dependency without recording it here.
- Imported source modules (if any) must keep their original LICENSE/NOTICE
  files and be listed in NOTICE.
- No reference clone is a build dependency.