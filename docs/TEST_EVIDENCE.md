# Test evidence index

Logs are stored under `docs/evidence/`. Red logs are preserved so that a green
run cannot hide a missing test or a regression.

| Phase | Slice | Red log | Green log |
|---|---|---|---|
| 0 | Workspace baseline | n/a | `docs/evidence/phase0-workspace.log` |
| 2 | Document core: round-trip, spans, editing | `docs/evidence/phase2-document-core-red.log` | `docs/evidence/phase2-document-core-green.log` |
| 2 | File service: scoped I/O, atomic saves, conflicts, recents | `docs/evidence/phase2-file-service-red.log` | `docs/evidence/phase2-file-service-green.log` |
| 4 | Theme service: discovery, cascade order, resources | `docs/evidence/phase4-theme-service-red.log` | `docs/evidence/phase4-theme-service-green.log` |
| 1 | IPC: schema, size limits, allowlists, exactly-once | `docs/evidence/phase1-ipc-red.log` | `docs/evidence/phase1-ipc-green.log` |
| 1 | Runtime-approved roots | `docs/evidence/phase1-roots-red.log` | `docs/evidence/phase1-roots-green.log` |
| 1 | Shell text: CRLF/BOM preservation | `docs/evidence/phase1-shell-text-red.log` | `docs/evidence/phase1-shell-text-green.log` |
| 1 | Full workspace suite | n/a | `docs/evidence/phase1-workspace-tests.log` |
| 1 | Clippy (all targets) | n/a | `docs/evidence/phase1-clippy-final.log` |
| 1 | Native shell build | n/a | `docs/evidence/phase1-shell-build.log` |
| 1 | GUI smoke (window title, clean exit) | n/a | `docs/evidence/phase1-shell-smoke-2.log` |
| 5 | Export: clean HTML, resources, active content, YAML policy | `docs/evidence/phase5-export-red.log` | `docs/evidence/phase5-export-green.log` |

Rules:

- A red log must show the expected failure before implementation.
- A green log must show the full suite, not only the new test.
- Candidate tests are not Typora parity evidence.
- GUI/IME/theme pixel evidence must be added separately when available.