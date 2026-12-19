# Phase reports

All suites are candidate tests against synthetic fixtures. None is Typora
parity evidence.

## Phase 0 — baseline and legal scope

Changed: workspace `Cargo.toml`, `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`,
`DEPENDENCIES.md`, `docs/CLEAN_ROOM.md`, `docs/FEATURE_INVENTORY.md`,
`fixtures/` (synthetic, exact-byte CRLF/BOM/empty/no-final-newline files),
`.gitattributes`.

Evidence: `docs/evidence/phase0-workspace.log` (workspace compiles).
Stop gate: clean-room implementation accepted for this repository; Shawon's
EULA 4.2.7 review and theme redistribution reviews remain open. No proprietary
code was imported, so the legal gate does not block this clean-room work.

## Phase 2 — Rust document core and file fidelity

Changed: `crates/document-core` (block parser, exact spans, nested children,
byte-preserving `Document`), `crates/file-service` (scoped I/O, atomic saves,
external-change detection, recents).

Red/green:
- `docs/evidence/phase2-document-core-red.log` →
  `docs/evidence/phase2-document-core-green.log` (25 tests)
- `docs/evidence/phase2-file-service-red.log` →
  `docs/evidence/phase2-file-service-green.log` (12 tests)

Coverage: no-op byte-identical round trips, single-block patches, CRLF, BOM,
UTF-8/Chinese/emoji/graphemes, trailing spaces/tabs, setext headings,
reference links, front matter, raw HTML, footnotes, math, tasks, tables,
fences, nested blocks, empty documents, final-newline state, malformed UTF-8
rejection, external conflicts/deletion, and failure-injected atomic saves.

Unresolved: no approved Typora reference captures; no differential tests.

## Phase 4 — original Typora 1 theme compatibility (core)

Changed: `crates/theme-service`.

Red/green: `docs/evidence/phase4-theme-service-red.log` →
`docs/evidence/phase4-theme-service-green.log` (9 tests).

Coverage: discovery, exact cascade order (basic, theme, `base.user.css`,
`{theme}.user.css`), original CSS bytes, relative resource reporting,
remote blocking, light/dark/auto selection, traversal rejection.

Unresolved: compatibility DOM, computed-style/screenshot comparison, the
12-theme corpus, and per-theme reference reports are not done.

## Phase 5 — dedicated clean export (HTML)

Changed: `crates/export-service`.

Red/green: `docs/evidence/phase5-export-red.log` →
`docs/evidence/phase5-export-green.log` (10 tests).

Coverage: themed/unstyled HTML, no editing DOM, local data-URI embedding,
remote blocking, active-content removal with recorded transformations,
YAML export settings disabled by default, source immutability, tables,
tasks, math, footnotes.

Unresolved: PDF/image export, export reference captures, and DOM/PDF
geometry comparison are not done.

## Phase 1 — native host vertical slice

Changed: `src/app.rs`, `src/lib.rs`, `src/main.rs`, `src/text.rs`,
`web/`, `tauri.conf.json`, `capabilities/`, `icons/` (generated original),
plus runtime-approved root support in `file-service` and `ipc`.

Red/green:
- `docs/evidence/phase1-shell-text-red.log` →
  `docs/evidence/phase1-shell-text-green.log` (3 tests)
- `docs/evidence/phase1-roots-red.log` →
  `docs/evidence/phase1-roots-green.log` (file-service + IPC roots)
- IPC: `docs/evidence/phase1-ipc-red.log` →
  `docs/evidence/phase1-ipc-green.log` (15 tests)

Smoke/build: `docs/evidence/phase1-shell-build.log`,
`docs/evidence/phase1-workspace-tests.log`,
`docs/evidence/phase1-shell-smoke-2.log` (window title `jotter`, close exit
code 0).

Stop gate: **open / not passed**. See `docs/PHASE1_HOST_GATE.md`. Pixel,
menu-click, IME, DPI, overlay, and full process-tree evidence remain manual
work. Find/replace and table controls are unimplemented.

## Later phases

Phase 3 editing behavior and Phase 6 hardening/packaging are not complete.
See `docs/FEATURE_INVENTORY.md` for per-feature status.