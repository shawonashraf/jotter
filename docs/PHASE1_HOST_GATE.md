# Phase 1 native host gate

Status date: 2026-12-19

## Candidate architecture

- Tauri 2 / Wry native shell (Windows WebView2).
- OS-native menus and `rfd` file dialogs.
- About and Preferences are separate top-level native windows, an allowed
  alternative to fragile in-WebView modal overlays.
- The GPUI + WebView2 arrangement from the feasibility spike is not used.
- Rust owns canonical document bytes, file I/O, themes, IPC validation, and
  export. The browser layer is a source textarea plus a preview rendered by
  the dedicated export service.

## Automated evidence

| Check | Result | Log |
|---|---|---|
| `cargo check -p jotter` | pass | `docs/evidence/phase1-shell-check-2.log` |
| `cargo build -p jotter` | pass | `docs/evidence/phase1-shell-build.log` |
| Shell text tests (CRLF/BOM preservation) | 3 passed | `docs/evidence/phase1-shell-text-green.log` |
| Full workspace suite | all passed | `docs/evidence/phase1-workspace-tests.log` |
| GUI smoke: process launches, main window title `jotter` | pass | `docs/evidence/phase1-shell-smoke-2.log` |
| GUI smoke: `CloseMainWindow`, exit code 0 | pass | `docs/evidence/phase1-shell-smoke-2.log` |

The first smoke attempt closed the window before the app finished loading and
was killed by the harness. It is preserved in
`docs/evidence/phase1-shell-smoke.log` and is not treated as a clean-exit
result. The rerun waited for the window title and observed exit code 0.

## Gate checklist

| Requirement | Status |
|---|---|
| Native menu opens and every item is clickable | unverified (needs pixel + input capture) |
| About/Preferences paint above editor and close | candidate-only (separate windows; needs pixel capture) |
| Find/replace popover, tooltips, table controls | unimplemented |
| Mouse/keyboard focus between native UI and editor | unverified |
| Real IME composition | unverified |
| 100%/150%/200% resize and DPI scaling | unverified |
| Valid IPC exactly once; malformed/oversized rejected | candidate-only (15 IPC tests) |
| Closing leaves no renderer/WebView/helper process | partial: jotter process exit 0; full process-tree audit pending |

## Stop-gate decision

**OPEN / not passed.** The candidate builds, launches, and exits cleanly, but
the gate requires pixel and input evidence that this headless session cannot
produce, and the find/replace/table overlay slice is not implemented. No
editor behavior or theme parity claim is made. Before Phase 3 editing work is
considered validated, Shawon must run the manual capture checklist:

1. Open every native menu and click every item; capture screenshots.
2. Open About and Preferences; verify they paint above the editor, accept
   input, and close.
3. Exercise focus transitions and a real IME composition in the editor.
4. Resize at 100%, 150%, and 200% scaling; check for stale pixels/offsets.
5. Audit the full process tree after closing the main window.

Approved Typora 1 reference captures are still required before any
`reference-captured` or `parity-tested` status can be assigned.