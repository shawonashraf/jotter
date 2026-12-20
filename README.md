# Jotter

Jotter is an open-source, single-pane WYSIWYG Markdown desktop editor for Windows, macOS, and Linux (`.deb` and `.rpm`).

## Features

- **Distraction-free WYSIWYG editing:** Live inline formatting with clean Markdown round-tripping, plus a toggleable Source Code Mode (`Ctrl+/` / `Cmd+/`).
- **Math & diagrams:** Live MathJax 4 LaTeX rendering (inline `$...$` and display `$$...$$` with equation numbering) and Mermaid / flowchart diagrams.
- **Navigation & workspace:** Collapsible sidebar with Outline and File tree tabs, Quick Open, Find & Replace, Focus Mode, Typewriter Mode, and word/character count.
- **Multi-window native app & export:** Native menus and windows built with Rust + Tauri 2, with clean export to HTML, PDF, and PNG.

## Typora 1 Theme Compatibility

Jotter is compatible with **unmodified Typora 1 `.css` themes** (note: Typora 2's `theme.toml` format is not supported).

- Themes are loaded verbatim without rewriting CSS, preserving relative `@import` rules, local fonts, and images in exact Typora 1 cascade order (`base` → `<theme>.css` → `base.user.css` → `<theme>.user.css`).
- Includes bundled clean-room `jotter-light` and `jotter-dark` themes with Light, Dark, and Follow System appearance switching.
- **Using a Typora 1 theme:**
  1. Open your themes directory via **Themes → Open Themes Folder** (or pick a custom folder under **File → Preferences → Appearance → Choose Themes Folder…**).
  2. Drop any Typora 1 `.css` file and its asset folder into that directory, then click **Themes → Refresh Themes** and select it.

## Local Development

### Prerequisites

- **Rust:** pinned via `rust-toolchain.toml` (`1.100.1` with the `wasm32-unknown-unknown` target)
- **`wasm-bindgen` CLI:** `0.2.129` on `PATH` (or set `WASM_BINDGEN_BIN`)
  ```bash
  cargo install wasm-bindgen-cli --version 0.2.129 --locked
  ```
- **Node.js & pnpm:** Node 24+ and pnpm 12+
- **Linux system packages (Debian/Ubuntu):**
  ```bash
  sudo apt-get update && sudo apt-get install -y \
    libwebkit2gtk-4.1-dev build-essential curl wget file \
    libxdo-dev libssl-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev
  ```

### Build and Run

```bash
# 1. Install frontend dependencies
pnpm --dir frontend install

# 2. Build the Rust WASM parser bindings and frontend bundle
pnpm --dir frontend wasm
pnpm --dir frontend build

# 3. Build and run Jotter
cargo run -p jotter
# Or open a file directly:
cargo run -p jotter -- path/to/document.md
```

### Tests and Checks

```bash
# Frontend unit tests and typecheck
pnpm --dir frontend test
pnpm --dir frontend typecheck

# Rust tests and clippy
cargo test --workspace
cargo +stable clippy --workspace --all-targets

# Playwright end-to-end tests
pnpm --dir frontend test:e2e
```

## License

Apache-2.0. See [LICENSE](LICENSE), [NOTICE](NOTICE), and [DEPENDENCIES.md](DEPENDENCIES.md).
