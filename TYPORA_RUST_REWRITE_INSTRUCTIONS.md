# Typora 1-compatible Rust editor: coding-agent handoff

Date: 2026-12-19  
Status: Feasibility handoff, not a parity certification  
Reference target: Typora 1.14.18 behavior and existing Typora 1 CSS themes  
Primary development machine: Windows 11 x64

## Agent startup

Read the entire document before writing code. Start with phase 0 only. After each phase, report the changed files, exact red/green test output, unresolved failures, and the stop-gate decision. Ask Shawon for approved Typora 1 reference captures whenever a parity claim requires them. Do not skip a failed gate or declare completion from candidate tests alone.

## 1. Mission

Build a new Markdown editor with a Rust-owned native shell, document model, file handling, settings, and export orchestration. Preserve the simple Typora 1 editing behavior that Shawon values, and load existing Typora 1 CSS themes without rewriting them.

The target is **not** Typora 2's new editor or its `theme.toml` contract. Typora's current documentation says Typora 1 CSS needs changes for Typora 2, and that Typora 1 `.css` themes do not work there.[1][2] Do not implement only the Typora 2 contract and call that existing-theme support.

"1:1 feature parity" is an acceptance requirement, not a claim about the current evidence. A feature is not parity-complete until its behavior has a reference capture and a passing differential test.

## 2. Non-negotiable constraints

1. **Clean-room implementation only.** Do not decompile, disassemble, or further inspect Typora's compiled application bytecode. Typora's EULA clause 4.2.7 restricts adaptation, decompilation, reverse engineering, disassembly, source derivation, modification, and derivative works except to the extent permitted by applicable law.[3] Shawon must review that clause and applicable law before any further reverse engineering. This handoff intentionally uses public documentation, approved behavior captures, synthetic fixtures, and open-source references instead.
2. **Do not copy Typora's proprietary application code, compiled resources, built-in themes, fonts, or installers into the new project.** Existing user themes may be loaded from the user's Themes folder at runtime with permission. Redistribution requires a separate license review.
3. **Do not bypass Typora debugging restrictions.** A debugging launch returned zero CDP targets, but the cause was not established. Use a normal isolated GUI and user-approved manual captures. Do not describe the zero-target result as a proven intentional restriction.
4. **Use synthetic documents only.** Never open personal drafts, normal profiles, credentials, or private configuration during tests.
5. **Do not rewrite theme CSS to make a test pass.** Preserve original bytes and relative asset URLs. Record any security transformation separately from visual compatibility.
6. **Do not use the tested GPUI + WebView2 arrangement.** Its required native overlays failed. GPUI's own documentation says Windows retains native child-view behavior on both backends, and the local probe reproduced the problem.[15]
7. **Use strict TDD.** Write one failing behavioral test, watch it fail for the expected reason, implement the smallest change, watch it pass, refactor, and run the full suite. Do not write production code before its failing test.
8. **Debug from evidence.** Reproduce the exact symptom, trace the root cause, change one variable at a time, and preserve the failing log. Do not delete or weaken a test to hide a regression.
9. **Keep reference repositories unchanged.** Build in a new workspace. Reviewed modules may be imported only with their license and notice obligations intact.
10. **Stop at failed architecture gates.** Do not hide missing menus, dialogs, export content, or theme behavior behind a visually plausible demo.

## 3. Defaults when this document is silent

These are explicit assumptions, not measured facts:

- Windows is the first target. macOS and Linux follow only after the Windows host gate passes.
- Rust owns the shell, document core, file I/O, settings, IPC validation, and export orchestration. A TypeScript browser editing layer is acceptable for the first implementation. If "Rust rewrite" means all editing logic must also be Rust, stop and renegotiate scope because that approach has not been validated.
- Native HTML, HTML without styles, PDF, and image export are first-milestone requirements. Pandoc formats such as Word, RTF, and LaTeX are a later milestone.
- Remote fonts and remote images are blocked by default, with an explicit user setting and per-request logging.
- Typora 1 CSS themes are loaded at runtime. They are not bundled into the installer.
- The first implementation may import reviewed open-source modules. It must not become an unreviewed wholesale fork.

## 4. What the feasibility work actually established

| Area | Measured result | What it does not prove |
|---|---|---|
| GPUI + WebView2 host | Build, page rendering, IPC validation, and 150% resize passed. About dialog pixels and Close behavior failed. | A viable Typora-like native host. Keyboard and IME parity were not established. |
| Theme corpus | All 12 themes rendered with distinct screenshots and per-theme JSON. Local fonts, imports, cascade order, and Pixyll source-mode colors worked in the candidate. | Drop-in visual compatibility with Typora. Reference computed styles were not captured. |
| Static CSS coverage | 508 of 1,657 Typora selectors exactly matched Marpora selectors, 30.66%. The audit also found 375 Typora class names and 94 IDs absent from Marpora's base CSS. | Cascade or pixel equivalence. Selector accounting is not visual parity. |
| Marpora editing | 25 Rust tests, 40 web unit tests, 300 Windows/Chromium checks, and 11 targeted probes passed after harness and platform fixes. | Direct Typora behavioral equality. |
| Marpora performance sample | 1,000 paragraphs resynchronized in 199 ms and one edit flushed in 14 ms, with about 24.5 MB used JS heap. | A Typora performance budget or cross-machine guarantee. |
| yfmd editing | 322 unit tests, 37 Playwright tests, and 8 external probes passed. Real IME, grapheme movement, and untouched-source preservation passed. | Direct Typora equality, dependency safety, or export parity. |
| Export | Dedicated clean export was not completed. Earlier browser-print PDFs contained editing metadata and Markdown markers. | Clean HTML or PDF parity. |
| Direct Typora reference | A normal isolated GUI opened a synthetic fixture. | A differential reference pack for editing, computed styles, or export. |
| Process cleanup | Final cleanup verified zero target processes and zero listeners on ports 1420, 1422, and 9222. | Anything about application behavior. |

### Results that must not be misread

- Twelve rendered themes do not prove twelve compatible themes.
- An accessibility-tree dialog does not prove a visible, clickable overlay. Check pixels and input as well.
- Candidate test passes do not prove Typora parity.
- Zero CDP targets do not prove why debugging failed.
- A readable PDF does not prove clean export.
- A long-running `pnpm exec vite` process is a development server, not a slow installation. Stop test servers after use.

## 5. Recommended architecture

Start with this structure, subject to the host gate in phase 1:

```text
Rust native shell
  Tauri 2 / Wry candidate, native menus, validated window and dialog behavior
                    |
                    v
       Schema-validated IPC and capability allowlists
                    |
                    v
RUST DOCUMENT CORE
  Markdown parser and serializer
  Exact source spans and byte-preserving patches
  File I/O, atomic saves, external-change handling
  Settings, themes, export orchestration
                    |
                    v
BROWSER EDITING LAYER
  ProseMirror compatibility DOM initially
  CodeMirror 6 Markdown-source layer as the measured fallback
                    |
                    v
TYPORA 1 COMPATIBILITY DOM AND ORIGINAL CSS
                    |
                    v
DEDICATED CLEAN HTML / PDF / IMAGE EXPORT
```

Wry provides cross-platform system WebViews, using WebView2 on Windows, WebKit on macOS, and WebKitGTK on Linux.[4] Tauri is a candidate shell, not an approved result; its first milestone is documented at its official quick-start page.[14] yfmd provides an existence proof for a Tauri 2 plus CodeMirror 6 architecture, but that does not validate this project's host requirements.[5]

### Crate and module boundaries

Create a new Cargo workspace with these logical components:

- `app-shell`: native windows, OS menus, dialogs, focus, lifecycle, and process cleanup.
- `document-core`: parser, serializer, source maps, patch application, and round-trip tests.
- `file-service`: scoped file access, atomic saves, reloads, external-change detection, and recent files.
- `theme-service`: theme discovery, original CSS loading, relative resources, cascade order, and light/dark state.
- `export-service`: clean HTML, PDF, and image generation from a dedicated export document, never from the live editing DOM.
- `ipc`: versioned messages, schema validation, size limits, path allowlists, and error reporting.
- `editor-web`: the browser editing layer and compatibility DOM.
- `fixtures` and `tests`: synthetic Markdown, reference captures, browser probes, screenshots, and logs.

Keep the Rust document core independent of any particular browser editor. The editor must not become the owner of canonical file bytes.

## 6. Editor candidate decision

| Candidate | Evidence | License and obligations | Recommendation |
|---|---|---|---|
| Marpora, commit `0c33b171d59484fd9e15a36aabf391772c3cdcd0` | Rust `comrak` core, ProseMirror editor, CodeMirror 5 source mode, compatibility DOM, strong round-trip and browser results | Apache-2.0. Preserve `LICENSE` and `NOTICE`. The NOTICE requires credit to Mohammad Askari and the Marpora project in redistributed derivatives.[6] | Best initial reference when a Rust-owned parser and document core are required. Import only reviewed modules and close the theme and Windows gaps. |
| yfmd, commit `6f89c2cd462a53063e900d746e79f925a3fb0c87` | CodeMirror 6 decorations over Markdown as the single source of truth, Tauri 2 shell, separate Markdown-it export pipeline, strong source-preservation results | MIT. Preserve the copyright and permission notice.[5] | Best fallback when untouched-source fidelity or its export pipeline measures better. Its editing logic is TypeScript, and its dependency warnings need review. |

Do not switch candidates because of preference alone. Switch only for a recorded blocker in host behavior, source fidelity, theme compatibility, export, security, or performance.

### Dependency warning to resolve before adopting yfmd

The yfmd installation reported **20 vulnerabilities: 1 low, 9 moderate, 6 high, and 4 critical**. npm also blocked the `esbuild@0.28.1` postinstall script through `allowScripts`. The tests ran, but that is not a security approval. Run a fresh audit, identify reachable vulnerable paths, update or replace affected dependencies, and record the result before production use.

## 7. Implementation phases and stop gates

### Phase 0: Baseline and legal scope

- [ ] Create a new repository and workspace. Do not modify the reference clones.
- [ ] Record the clean-room constraint and have Shawon review Typora EULA clause 4.2.7.[3]
- [ ] Add `LICENSE`, `NOTICE`, and a dependency inventory for every imported module.
- [ ] Copy only synthetic fixtures and public test evidence into the new repository.
- [ ] Create a feature inventory from public Typora documentation and user-approved Typora 1 behavior captures.
- [ ] Mark every feature as `unimplemented`, `candidate-only`, `reference-captured`, or `parity-tested`. Do not start with everything marked complete.

**Stop gate:** if clean-room development or the required license obligations are not accepted, stop before importing code.

### Phase 1: Native host vertical slice

Build the smallest application that opens a synthetic Markdown file, edits it, saves it, and closes cleanly.

Test all of the following with both pixel evidence and accessibility/input evidence:

- [ ] Native menu opens and every menu item is clickable.
- [ ] Modal About and Preferences dialogs paint above the editor and close correctly.
- [ ] Find/replace popover, tooltips, and table controls paint and receive input above the editor.
- [ ] Mouse and keyboard focus move between native UI and editor without typing into the wrong surface.
- [ ] Real IME composition works in the editor.
- [ ] Resize and restore work at 100%, 150%, and 200% display scaling without stale pixels or input offsets.
- [ ] Valid IPC arrives exactly once. Malformed and oversized messages are rejected safely.
- [ ] Closing the window leaves no renderer, WebView, or helper process behind.

**Stop gate:** the rejected reference host is `longbridge/gpui-kit` commit `ac69073c389c36ab5d86dd6e1125f2d70dc49832`.[11] If required overlays or input fail, change the host architecture before building more editor features. Acceptable directions include OS-native menus, separate top-level dialog windows, or overlays rendered inside the same WebView. Do not return to the invalidated GPUI arrangement without a new composition proof.

### Phase 2: Rust document core and file fidelity

Implement one vertical slice at a time, beginning with a no-op round trip.

Required tests include:

- [ ] An unchanged document is byte-identical after parse and serialization.
- [ ] Editing one block changes only that block's bytes.
- [ ] CRLF documents remain CRLF.
- [ ] UTF-8, Chinese text, emoji, and grapheme clusters survive unchanged.
- [ ] Trailing spaces, tabs, setext headings, reference-style links, and unusual whitespace survive untouched edits.
- [ ] Front matter, raw HTML, footnotes, math, tasks, tables, code fences, and nested blocks retain exact source spans.
- [ ] External file changes produce a minimal reload or conflict result, not a silent overwrite.
- [ ] Saves are atomic and a failed save does not destroy the previous file.
- [ ] Added fixtures cover BOM behavior, empty documents, final-newline behavior, and malformed UTF-8 policy. These were not established by the earlier spikes.

Marpora's existing Rust tests are useful reference cases, but the new implementation must have its own failing-first tests.[6]

### Phase 3: Typora 1 editing behavior

Build a reference pack before claiming parity. Use public documentation for the initial inventory and user-approved normal-GUI captures for exact behavior. Typora's public Markdown reference covers GFM-like blocks, tasks, code, math, tables, footnotes, YAML front matter, TOC, and callouts, while noting possible parser incompatibilities.[12]

Required behavior slices:

- [ ] Inline markers hide outside the caret and reveal inside the active span.
- [ ] Typing inside bold, italic, code, links, and raw HTML produces the expected Markdown.
- [ ] Enter, Backspace, Delete, Tab, and block shortcuts transform headings, quotes, lists, tasks, and fences correctly.
- [ ] Table navigation and row/column edits preserve valid source and caret position.
- [ ] Undo and redo restore logical Typora-style steps without unrelated reformatting.
- [ ] Real CDP or native IME composition works in plain text and inside formatted spans. Plain `insertText` alone is not an IME test.
- [ ] Arrow movement does not split surrogate pairs or emoji grapheme clusters.
- [ ] Copy, paste, and smart paste preserve the selected HTML, plain-text, and Markdown flavors.
- [ ] Source mode and WYSIWYG mode preserve the same canonical bytes.
- [ ] Find/replace, read-only mode, focus mode, and typewriter mode behave according to captured references.

For browser tests on Windows, use `Control` rather than macOS `Meta` shortcuts. After clicks or arrow keys, wait for the browser's asynchronous `selectionchange` update before reading ProseMirror state. The earlier failures from these two harness mistakes are preserved and must not be reported as editor defects.

### Phase 4: Original Typora 1 theme compatibility

Typora 1 loads styles in this order: basic styles, current theme, `base.user.css`, then `{current-theme}.user.css`.[16] Implement and test that exact order. Use Typora's Typora 1 theme guide for theme-folder, installation, and light/dark behavior.[17]

Required work:

- [ ] Load original theme CSS and relative fonts, images, and imports without rewriting them.
- [ ] Support light, dark, and auto appearance, source mode, selection, scrollbars, focus mode, sidebar, and window chrome.
- [ ] Reproduce the Typora 1 compatibility DOM rather than implementing only Typora 2's `.md-*` and `theme.toml` contract.[1][2]
- [ ] Test long-document mounting and scrolling. Do not rely on selectors that assume every block is always mounted.
- [ ] Capture reference computed styles and screenshots at a fixed viewport, initially 1200×900 at device scale factor 1, then at 100%, 150%, and 200% scaling.
- [ ] Report every theme individually. Never hide failures in an average.
- [ ] Record remote URL policy and every blocked or missing resource.

Start with the measured 12-theme corpus:

1. GitHub
2. Night
3. Newsprint
4. Pixyll
5. Whitey
6. Solarized Light
7. Solarized Dark
8. Dropbox
9. Han
10. Barfi
11. Formal Light Pro
12. Formal Dark Pro

The gallery repository and individual theme licenses must be reviewed before redistribution.[7] Solarized declares GPL-3.0 for the theme and separate font licenses, including SIL OFL for Mononoki.[8] Formal Light and Dark Pro declare MIT terms.[9][10] Built-in Typora themes remain local reference material unless their redistribution rights are established.

Known cases to preserve in the report:

- Marpora's static exact-selector coverage was only 30.66%, with substantial unmatched rules.
- Marpora's task item parent had `ul-list`, not `task-list`. The visual impact is unconfirmed because Typora's rendered parent DOM was not captured.
- Solarized returned 404 for an OTF resource but loaded its regular TTF fallback.
- Dropbox begins with malformed `import url(...)`, so its remote font was not requested.
- Barfi's Google Fonts request was intentionally blocked during testing.
- Pixyll source mode produced the expected `rgb(66, 139, 202)` heading and cursor colors in the candidate, but this is not a reference comparison.

**Stop gate:** if original themes require wholesale CSS conversion, report that the runtime compatibility goal has failed. A converter is a different product.

### Phase 5: Dedicated clean export

Do not print the live editor page. The earlier PDFs contained editing metadata and Markdown markers, so they are not valid export evidence.

Implement a separate export document and pipeline:

- [ ] Standalone themed HTML contains no caret, selection, source editor, toolbar, or editing metadata.
- [ ] HTML without styles ignores theme CSS as expected.
- [ ] Local fonts and images are embedded according to the chosen export profile. Remote resources follow the explicit network policy.
- [ ] Math, diagrams, tables, footnotes, alerts, TOC, code, and raw HTML follow captured export behavior.
- [ ] PDF uses the clean export document and preserves theme rules, page breaks, headers, footers, and metadata.
- [ ] Image export uses the same clean rendering path.
- [ ] Exporting does not mutate the Markdown source.
- [ ] YAML export settings are disabled by default. Typora requires the explicit preference "Read and overwrite export settings from YAML front matters" before untrusted Markdown can overwrite native PDF/HTML export settings.[13]
- [ ] Pandoc detection and Word/RTF/LaTeX formats are isolated behind a later feature flag.

Compare exported files, not only screenshots. Inspect HTML DOM and text, PDF text and page geometry, resource requests, and console errors.

### Phase 6: Parity hardening and packaging

- [ ] Complete every P0 item in the feature inventory with reference evidence and a differential test.
- [ ] Run Rust, web, browser, theme, export, security, and packaging suites on every supported OS.
- [ ] Establish Typora reference performance budgets before claiming performance parity. The Marpora 199 ms/14 ms sample is only a candidate baseline.
- [ ] Test long documents, large images, many themes, repeated reloads, and external file changes.
- [ ] Run accessibility checks with real keyboard input, not only accessibility-tree snapshots.
- [ ] Run a fresh dependency audit and resolve unreviewed critical and high findings.
- [ ] Verify installer contents contain no proprietary Typora assets or personal files.
- [ ] Verify first launch, upgrade, uninstall, and clean process exit.

## 8. Feature inventory that must be completed before saying “1:1”

| Area | Required coverage |
|---|---|
| Files | Open, save, save-as, reload, external changes, atomic writes, recent files, file tree, deleted-file handling |
| Editing | Inline marks, blocks, source mode, undo/redo, IME, grapheme movement, clipboard, find/replace, read-only |
| Structures | Tables, tasks, quotes, lists, fences, raw HTML, links, images, front matter |
| Extensions | Math, diagrams, footnotes, TOC, alerts/callouts, highlight, superscript, subscript, emoji policy |
| Writing aids | Focus mode, typewriter mode, spellcheck, word/character count, outline, status bar |
| Appearance | Original Typora 1 themes, light/dark/auto, user CSS cascade, chrome, sidebar, selection, scrollbars |
| Windowing | Native menus, dialogs, popovers, tooltips, table controls, resizing, DPI scaling, clean exit |
| Export | Themed HTML, HTML without styles, PDF, image, resource policy, clean dedicated renderer |
| Later formats | Pandoc detection and configuration, Word, RTF, LaTeX/PDF and other captured formats |
| Quality | Performance, memory, accessibility, security, dependency audit, packaging, cross-platform behavior |

This table is an initial inventory, not proof that it is exhaustive. Add every behavior found in the approved Typora 1 reference pack.

## 9. Known technical pitfalls and required regressions

1. **Windows vendor-path bug:** Marpora's Vite middleware used OS-specific `path.normalize()` on a URL. On Windows this produced backslashes, while the middleware stripped and compared forward slashes. MathJax then failed to load. Use `path.posix.normalize()` for URL paths and add a regression test proving `/vendor/mathjax/tex-svg.js` returns JavaScript, not a 404 or HTML fallback.
2. **Temporary config:** `C:\Users\Shawon\typora-rust-spikes\reference\marpora\web\vite.windows.config.ts` is untracked test scaffolding. It contains the POSIX fix and an isolated port change. Do not commit it blindly or mistake it for upstream source.
3. **Toolchain:** the GPUI dependency graph failed on the default Rust toolchain with E0658 and built with Rust 1.100.1. Pin the toolchain required by the new workspace instead of changing the machine's global default. Marpora's WASM build used Rust 1.100.1 and `wasm-bindgen 0.2.129`.
4. **Harness shortcuts:** early WebKit and Chromium failures were caused by `Meta` versus `Control` and immediate selection reads. Preserve those logs, but do not misclassify them as application regressions.
5. **Overlay verification:** use screenshot pixel comparisons and click results. Accessibility output alone was misleading in the GPUI probe.
6. **Theme audits:** matched-selector counts are not pass scores. Separate missing DOM, dynamic state, pseudo-elements, cascade conflicts, and genuine incompatibilities.
7. **Remote resources:** make network policy explicit and deterministic. Record blocked requests and font fallback status.
8. **IPC and asset security:** validate message schema, type, size, and paths. Scope file and asset access to approved document and theme directories. Do not expose credential, SSH, GPG, AWS, or kube paths. yfmd's public architecture includes similar asset-path exclusions.[5]
9. **Active content:** treat theme files as data, never as trusted script. For standalone export, remove active content and record the transformation without silently changing visual CSS.
10. **Process cleanup:** stop Vite, browser, WebView, and reference processes after each test run and verify their ports and process trees are gone.

## 10. Definition of done

Do not call the rewrite complete until all of these are true:

- [ ] Every P0 feature has an approved Typora 1 reference capture and a passing differential test.
- [ ] Original Typora 1 themes work at runtime without CSS rewriting, or Shawon explicitly approves each narrow exception.
- [ ] Native menus, dialogs, find UI, and table controls are visibly painted and clickable above the editor.
- [ ] No-op and untouched-block round trips are byte-identical, including CRLF and unusual whitespace.
- [ ] Real IME, grapheme movement, undo/redo, clipboard, and source-mode tests pass.
- [ ] Clean HTML and PDF exports contain no editing machinery and preserve the selected theme and resources.
- [ ] YAML export settings and remote content follow explicit security defaults.
- [ ] All Rust, web, browser, theme, export, security, and packaging suites pass with no unexplained page errors.
- [ ] License, NOTICE, dependency, and installer-content reviews are complete.
- [ ] No test processes or listeners are left running.
- [ ] The final report lists every unsupported behavior. It does not hide gaps behind the phrase “1:1 parity.”

## 11. Evidence and reference locations

### Windows project and logs

- Project root: `C:\Users\Shawon\typora-rust-spikes`
- Logs and generated results: `C:\Users\Shawon\typora-rust-spikes\results`
- Reference clones: `C:\Users\Shawon\typora-rust-spikes\reference`
- Synthetic fixture: `C:\Users\Shawon\typora-rust-spikes\reference\fixture.md`
- Fixture SHA-256: `16cc10365d435fe1d6fe9f6349836d749403003f219630813873712363b6a363`

Important logs:

- `003-marpora-e2e-windows-chromium-final.log`: final 300-check browser run.
- `003-marpora-editing-probe-final.log`: final 11-check targeted run.
- `003-marpora-rust-tests.log`: 25 Rust core and round-trip tests.
- `003-marpora-vitest.log` and `003-marpora-typecheck.log`: web unit tests and typecheck.
- `003-marpora-render-probe-before-posix.json`: MathJax failure evidence.
- `003-marpora-render-probe.json`: successful render probe after the temporary POSIX config.
- `002-theme-results.json` and `002-theme-spike-corpus.log`: 12-theme corpus results.

### Hermes staging area

- Spike reports: `/opt/data/typora-rust-spikes/spikes/001-gpui-webview/README.md`, `/opt/data/typora-rust-spikes/spikes/002-theme-compat/README.md`, and `/opt/data/typora-rust-spikes/spikes/003-markdown-editing/README.md`.
- yfmd machine-readable summary: `/opt/data/typora-rust-spikes/results/yfmd-agent/summary.json`.
- yfmd exact commands: `/opt/data/typora-rust-spikes/results/yfmd-agent/commands.jsonl`.
- yfmd external probe results: `/opt/data/typora-rust-spikes/results/yfmd-agent/external-probe-results.json`.

### Pinned open-source references

- Marpora: `https://github.com/farvisun/marpora.git`, commit `0c33b171d59484fd9e15a36aabf391772c3cdcd0`.
- yfmd: `https://github.com/automaticdai/yfmd.git`, commit `6f89c2cd462a53063e900d746e79f925a3fb0c87`.
- Theme gallery: `https://github.com/typora/theme.typora.io.git`, commit `a1c4d9c4cc4aae2f1005be311ec5166a525a90a4`.
- Solarized: `https://github.com/belenos/typora-solarized.git`, commit `de22beaf8095573c25fd213f581158a3a6a49ac4`.
- Formal Light Pro: commit `d85fe176e7afc2eabaf1d73b5b6581a4ccc2eea4`.
- Formal Dark Pro: commit `be9fb5937f792cb0f260c5037740a0e95185e1cb`.
- Barfi release ZIP SHA-256: `ca873a38604b8fa9ae20aae513865003ca85e9c213982681ecd5fcc5283c4784`.

Do not use the extracted Typora ASAR, compiled bytecode, printable-string dumps, personal profiles, or personal documents as implementation inputs.

## Sources

[1] https://docs.typora.io/guide/custom-css
[2] https://docs.typora.io/guide/themes
[3] https://docs.typora.io/guide/license-agreement
[4] https://docs.rs/wry/latest/wry/index.html
[5] https://github.com/automaticdai/yfmd
[6] https://github.com/farvisun/marpora
[7] https://github.com/typora/theme.typora.io
[8] https://github.com/belenos/typora-solarized
[9] https://github.com/AndrewYY5178/formal-light-pro-typora-theme
[10] https://github.com/AndrewYY5178/formal-dark-pro-typora-theme
[11] https://github.com/longbridge/gpui-kit
[12] https://support.typora.io/Markdown-Reference
[13] https://support.typora.io/Export
[14] https://v2.tauri.app/start
[15] https://gpui-kit.com/docs/webview
[16] https://support.typora.io/Add-Custom-CSS
[17] https://support.typora.io/About-Themes
