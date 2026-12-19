# Synthetic fixtures

Every file in this directory is synthetic and safe to redistribute. No personal
draft, profile, credential, or Typora proprietary resource is present.

| File | Purpose |
|---|---|
| `basic.md` | Common blocks and inline marks |
| `structures.md` | Front matter, setext, raw HTML, footnotes, math, tasks, tables, fences, nested blocks, reference links, trailing whitespace |
| `unicode.md` | UTF-8, Chinese, emoji, combining marks, grapheme clusters |
| `crlf.md` | CRLF line endings |
| `bom.md` | UTF-8 BOM prefix |
| `no-final-newline.md` | Missing final newline |
| `empty.md` | Empty document |

Fixtures with exact bytes (`crlf.md`, `bom.md`, `no-final-newline.md`) are
verified by byte-level tests, not only by text comparison.