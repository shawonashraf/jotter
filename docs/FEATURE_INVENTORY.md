# jotter feature inventory

Status vocabulary:

- `unimplemented`: no code or only a stub.
- `candidate-only`: implemented and tested against synthetic fixtures, but no
  approved Typora 1 reference capture or differential test.
- `reference-captured`: an approved Typora 1 capture exists.
- `parity-tested`: a differential test passes against the approved capture.

No feature is `parity-tested` at this time. Candidate tests never imply Typora
parity.

| Area | Feature | Status | Evidence / notes |
|---|---|---|---|
| Files | Open / save / save-as | candidate-only | `file-service` + native dialogs; host gate open |
| Files | Atomic writes | candidate-only | Temp + sync + rename; failure-injection test |
| Files | External-change detection | candidate-only | Content-hash stamps; conflict/deleted results |
| Files | Recent files | candidate-only | Deduplicated, capped, JSON persistence |
| Files | File tree / deleted-file handling | unimplemented | Later milestone |
| Editing | Inline mark hiding/revealing | unimplemented | Phase 3; needs reference pack |
| Editing | Block shortcuts | unimplemented | Phase 3 |
| Editing | Tables / tasks / quotes / lists / fences | unimplemented | Phase 3 |
| Editing | Undo / redo | unimplemented | Phase 3 |
| Editing | IME composition | unimplemented | Phase 1/3; real IME required |
| Editing | Grapheme-safe movement | unimplemented | Phase 3 |
| Editing | Clipboard / smart paste | unimplemented | Phase 3 |
| Editing | Source mode | candidate-only | Textarea source over Rust canonical bytes; no Typora capture |
| Editing | Find / replace | unimplemented | Phase 3 |
| Editing | Read-only / focus / typewriter | unimplemented | Phase 3 |
| Structures | Front matter / raw HTML / footnotes / math | candidate-only | Exact source spans in `document-core`; no Typora capture |
| Structures | Tables / code fences / nested blocks | candidate-only | Exact source spans in `document-core`; no Typora capture |
| Files | Byte-preserving document model | candidate-only | `document-core`: no-op round-trip, CRLF/BOM/Unicode, block patch |
| Extensions | Diagrams / TOC / alerts | unimplemented | Later milestone |
| Extensions | Highlight / super / subscript / emoji | unimplemented | Later milestone |
| Writing aids | Word count / outline / status bar | unimplemented | Later milestone |
| Appearance | Typora 1 CSS runtime loading | candidate-only | Original CSS bytes preserved; no reference computed styles |
| Appearance | Light / dark / auto | candidate-only | Deterministic selection API; OS appearance wiring pending |
| Appearance | User CSS cascade order | candidate-only | basic → theme → base.user.css → theme.user.css test |
| Windowing | Native menus / dialogs | candidate-only | Tauri menus, rfd dialogs, separate windows; pixel/input gate open |
| Windowing | DPI scaling / clean exit | candidate-only | Clean-exit smoke passed; DPI scaling unverified |
| Export | Themed HTML / HTML without styles | candidate-only | Dedicated renderer; no editing DOM; no reference export capture |
| Export | PDF / image | unimplemented | Phase 5; needs native renderer |
| Export | YAML export settings opt-in | candidate-only | Disabled by default; ignored keys reported |
| Export | Standalone resources / active content | candidate-only | Local data-URI embedding; scripts/handlers removed and recorded |
| Later formats | Pandoc / Word / RTF / LaTeX | unimplemented | Feature-flagged later |
| Quality | Performance / memory / accessibility | unimplemented | Phase 6 |
| Quality | Dependency / installer audit | unimplemented | Phase 6 |
| Windowing | IPC validation | candidate-only | Versioned schema, 1 MiB default limit, path allowlist, duplicate-id suppression |

## Reference captures

None approved yet. Ask Shawon for captures before marking any feature
`reference-captured` or `parity-tested`.