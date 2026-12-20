// About window displaying version and Apache-2.0 / Marpora attribution.

import type { AppInfo } from "../ipc";

export function About(props: { info: AppInfo }) {
  return (
    <div class="window">
      <div class="window-content">
        <div class="content" style={{ "max-width": "520px", margin: "0 auto", padding: "32px 24px" }}>
          <h1 style={{ margin: "0 0 6px", "font-size": "24px" }}>{props.info.name}</h1>
          <p style={{ margin: "0 0 18px", color: "var(--hint-color)" }}>
            Version {props.info.version} · License: Apache-2.0
          </p>
          <p style={{ margin: "0 0 12px" }}>
            Clean-room, offline-first Markdown editor with live WYSIWYG editing, lossless block patching, and
            Typora 1 CSS theme compatibility.
          </p>
          <h5 style={{ margin: "20px 0 8px" }}>Open-Source Attribution</h5>
          <p style={{ margin: "0 0 8px", "font-size": "12px", "line-height": "1.5" }}>
            Portions of the Markdown/ProseMirror bridge, block-preserving document core, chrome layout, and default
            themes are adapted from <strong>Marpora</strong> (commit{" "}
            <code>0c33b171d59484fd9e15a36aabf391772c3cdcd0</code>), Copyright 2026 Mohammad Askari, licensed under
            the Apache License, Version 2.0.
          </p>
          <p style={{ margin: "0", "font-size": "12px", color: "var(--hint-color)" }}>
            Math rendering uses MathJax (Apache-2.0); diagrams use Mermaid (MIT) and flowchart.js (MIT); code editing
            uses CodeMirror 5 (MIT).
          </p>
        </div>
      </div>
    </div>
  );
}
