// Diagram panel rendered beneath `mermaid` and `flow` / `flowchart` code fences
// with Typora 1 markup (`.md-diagram.md-fences-advanced` + `.md-diagram-panel`).
// Unfocused, CSS hides the fenced source and shows only the SVG diagram; focused,
// the editable source displays above the live diagram preview.
//
// Adapted from Marpora (`web/src/editor/diagramview.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { type DiagramKind, diagramKind, drawDiagram, resetMermaidTheme } from "../diagram";
import type { DiagramPanelHandle } from "./fence";

const panels = new Map<Element, DiagramPanel>();

const observers = new Map<Element | null, IntersectionObserver>();

function getObserver(fence: Element): IntersectionObserver | null {
  if (typeof IntersectionObserver === "undefined") return null;
  const root = fence.closest("content");
  let obs = observers.get(root);
  if (!obs) {
    obs = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) panels.get(entry.target)?.show();
        }
      },
      { root, rootMargin: "800px 0px" },
    );
    observers.set(root, obs);
  }
  return obs;
}

export class DiagramPanel {
  readonly panel: HTMLElement;
  private preview: HTMLElement;
  private error: HTMLElement;
  private visible = false;
  private drawn: string | null = null;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private drawing: Promise<void> = Promise.resolve();
  private observer: IntersectionObserver | null = null;

  constructor(
    private fence: HTMLElement,
    private kind: DiagramKind,
    private text: string,
  ) {
    this.panel = document.createElement("div");
    this.panel.className = "md-diagram-panel md-fences-adv-panel";
    this.panel.contentEditable = "false";

    const header = document.createElement("div");
    header.className = "md-diagram-panel-header md-fences-adv-panel-header";
    this.preview = document.createElement("div");
    this.preview.className = "md-diagram-panel-preview md-fences-adv-panel-preview";
    this.error = document.createElement("div");
    this.error.className = "md-diagram-panel-error md-fences-adv-panel-error";
    this.panel.append(header, this.preview, this.error);

    panels.set(fence, this);
    if (typeof IntersectionObserver === "undefined") {
      this.show();
    } else if (fence.isConnected) {
      this.observer = getObserver(fence);
      this.observer?.observe(fence);
    } else {
      const attach = () => {
        if (!panels.has(this.fence) || this.visible) return;
        this.observer = getObserver(this.fence);
        this.observer?.observe(this.fence);
      };
      if (typeof requestAnimationFrame !== "undefined") requestAnimationFrame(attach);
      else queueMicrotask(attach);
    }
  }

  /** Attach the panel and render once the fence enters the viewport buffer. */
  show(): void {
    if (this.visible) return;
    this.visible = true;
    this.observer?.unobserve(this.fence);
    this.observer = null;
    this.fence.classList.add("md-diagram", "md-fences-advanced");
    this.fence.append(this.panel);
    void this.draw();
  }

  /** Update diagram kind or source, debounced 200ms while typing. */
  set(kind: DiagramKind, text: string): void {
    if (kind === this.kind && text === this.text) return;
    this.kind = kind;
    this.text = text;
    if (!this.visible) return;
    if (this.timer) clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.draw(), 200);
  }

  setFocused(_focused: boolean): void {
    // Panel sits in normal flow beneath `.CodeMirror` when focused.
  }

  /** Force a redraw even when the source is unchanged (e.g. after theme change). */
  redraw(): void {
    this.drawn = null;
    if (this.visible) void this.draw();
  }

  drawNow(): void {
    if (this.timer) {
      clearTimeout(this.timer);
      this.timer = null;
    }
    if (this.visible) void this.draw();
    else this.show();
  }

  settled(): Promise<void> {
    return this.drawing;
  }

  private draw(): Promise<void> {
    this.drawing = this.drawing.then(async () => {
      const key = `${this.kind}\0${this.text}`;
      if (key === this.drawn || !panels.has(this.fence)) return;
      this.drawn = key;
      this.fence.removeAttribute("mermaid-type");
      if (this.kind === "mermaid") {
        const first = this.text.match(/^\s*(\w+)/m)?.[1] ?? "";
        this.fence.setAttribute("mermaid-type", first.toLowerCase());
      }
      try {
        const out = await drawDiagram(this.kind, this.text, this.preview);
        this.error.textContent = "";
        if (out.mermaidType) this.fence.setAttribute("mermaid-type", out.mermaidType);
      } catch (err) {
        this.error.textContent = err instanceof Error ? err.message : String(err);
      }
    });
    return this.drawing;
  }

  destroy(): void {
    if (this.timer) clearTimeout(this.timer);
    this.observer?.unobserve(this.fence);
    this.observer = null;
    panels.delete(this.fence);
    this.panel.remove();
    this.fence.classList.remove("md-diagram", "md-fences-advanced");
    this.fence.removeAttribute("mermaid-type");
  }
}

/** `DiagramPanelFactory` registered with `FenceView` via `registerNodeViewHooks`. */
export function createDiagramPanel(
  host: HTMLElement,
  lang: string,
  source: string,
): DiagramPanelHandle | null {
  const kind = diagramKind(lang);
  if (!kind) return null;
  const view = new DiagramPanel(host, kind, source);
  return {
    panel: view.panel,
    set(nextLang: string, nextSource: string) {
      const nextKind = diagramKind(nextLang);
      if (nextKind) view.set(nextKind, nextSource);
    },
    setFocused(focused: boolean) {
      view.setFocused(focused);
    },
    destroy() {
      view.destroy();
    },
  };
}

/** Draw every mounted diagram immediately. */
export async function drawAllDiagrams(): Promise<void> {
  const all = [...panels.values()];
  for (const p of all) p.drawNow();
  await Promise.all(all.map((p) => p.settled()));
}

/** Re-read active theme CSS variables and redraw every mounted diagram. */
export function refreshDiagrams(): void {
  resetMermaidTheme();
  for (const p of panels.values()) p.redraw();
}
