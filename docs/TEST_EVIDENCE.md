# Test evidence index

Logs are stored under `docs/evidence/`. Red logs are preserved so that a green
run cannot hide a missing test or a regression.

| Phase | Slice | Red log | Green log |
|---|---|---|---|
| 0 | Workspace baseline | n/a | `docs/evidence/phase0-workspace.log` |

Rules:

- A red log must show the expected failure before implementation.
- A green log must show the full suite, not only the new test.
- Candidate tests are not Typora parity evidence.
- GUI/IME/theme pixel evidence must be added separately when available.