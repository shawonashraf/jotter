// ProseMirror NodeViews with clean registration hook points for Task 8 (`math_inline`,
// `math_block`, and `diagram` panels) plus minimal fallback DOM renderers so math and
// fences remain clean and editable before MathJax 4 / Mermaid / flowchart.js attach.
//
// Adapted from Marpora (`web/src/editor/nodeviews.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import type { Node as PMNode } from "prosemirror-model";
import { NodeSelection, Plugin, PluginKey, TextSelection } from "prosemirror-state";
import type { Decoration, EditorView, NodeView, NodeViewConstructor } from "prosemirror-view";
import { QuoteView } from "./alert";
import { type DiagramPanelFactory, FenceView, setDiagramPanelFactory } from "./fence";
import { HtmlBlockView, HtmlInlineView } from "./html";
import { TableView } from "./table";

export interface ViewContext {
  /** Convert a document image path into a URL loadable by the webview. */
  assetUrl(src: string): string;
}

/**
 * Clean Task 8 hook points: register MathJax 4 (`math_inline`, `math_block`) and
 * diagram (`mermaid` / `flowchart.js`) renderers without modifying `editor.ts`.
 */
export interface NodeViewHooks {
  math_inline?: NodeViewConstructor;
  math_block?: NodeViewConstructor;
  diagram?: DiagramPanelFactory;
}

const registeredHooks: {
  math_inline: NodeViewConstructor | null;
  math_block: NodeViewConstructor | null;
} = {
  math_inline: null,
  math_block: null,
};

export function registerNodeViewHooks(hooks: Partial<NodeViewHooks>): void {
  if ("math_inline" in hooks) registeredHooks.math_inline = hooks.math_inline ?? null;
  if ("math_block" in hooks) registeredHooks.math_block = hooks.math_block ?? null;
  if ("diagram" in hooks) setDiagramPanelFactory(hooks.diagram ?? null);
}

// ---- Fallback math NodeViews (replaced seamlessly when Task 8 registers MathJax 4) ----

class MathInlineFallbackView implements NodeView {
  dom: HTMLElement;
  private texSpan: HTMLElement;

  constructor(
    private node: PMNode,
    private view: EditorView,
    private getPos: () => number | undefined,
  ) {
    this.dom = document.createElement("span");
    this.dom.className = "md-inline-math";
    this.dom.setAttribute("md-inline", "math");
    this.dom.contentEditable = "false";

    const before = document.createElement("span");
    before.className = "md-meta md-before";
    before.textContent = "$";

    this.texSpan = document.createElement("span");
    this.texSpan.className = "md-inline-math-src";
    this.texSpan.contentEditable = "plaintext-only";
    this.texSpan.spellcheck = false;
    this.texSpan.textContent = String(node.attrs.tex ?? "");
    this.texSpan.addEventListener("input", () => {
      const pos = this.getPos();
      if (pos === undefined) return;
      const tr = this.view.state.tr.setNodeMarkup(pos, null, {
        ...this.node.attrs,
        tex: this.texSpan.textContent ?? "",
      });
      this.view.dispatch(tr.setSelection(NodeSelection.create(tr.doc, pos)));
    });

    const after = document.createElement("span");
    after.className = "md-meta md-after";
    after.textContent = "$";

    this.dom.append(before, this.texSpan, after);
  }

  update(node: PMNode): boolean {
    if (node.type !== this.node.type) return false;
    this.node = node;
    if (document.activeElement !== this.texSpan) {
      this.texSpan.textContent = String(node.attrs.tex ?? "");
    }
    return true;
  }

  selectNode(): void {
    this.dom.classList.add("md-expand");
  }

  deselectNode(): void {
    this.dom.classList.remove("md-expand");
  }

  stopEvent(event: Event): boolean {
    return this.texSpan.contains(event.target as Node);
  }

  ignoreMutation(): boolean {
    return true;
  }
}

class MathBlockFallbackView implements NodeView {
  dom: HTMLElement;
  contentDOM: HTMLElement;
  private preview: HTMLElement;

  constructor(
    private node: PMNode,
    private view: EditorView,
    private getPos: () => number | undefined,
    decorations: readonly Decoration[],
  ) {
    this.dom = document.createElement("div");
    this.dom.className = "mathjax-block md-math-block md-rawblock md-end-block";
    this.dom.setAttribute("mdtype", "math_block");
    this.dom.spellcheck = false;
    this.dom.classList.toggle("md-rawblock-on-edit", decorations.some((d) => Boolean(d.spec.focus)));

    const tooltip = document.createElement("div");
    tooltip.className = "md-rawblock-tooltip md-rawblock-control";
    tooltip.contentEditable = "false";
    const name = document.createElement("span");
    name.className = "md-rawblock-tooltip-name";
    name.textContent = "Math";
    tooltip.append(name);

    const panel = document.createElement("div");
    panel.className = "md-mathblock-panel md-rawblock-control";
    this.contentDOM = document.createElement("pre");
    this.contentDOM.className = "md-rawblock-input md-mathblock-input";
    panel.append(this.contentDOM);

    this.preview = document.createElement("div");
    this.preview.className = "md-math-container md-rawblock-container";
    this.preview.contentEditable = "false";
    this.preview.textContent = node.textContent || " ";
    this.preview.addEventListener("mousedown", (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      const pos = this.getPos();
      if (pos === undefined) return;
      this.view.dispatch(
        this.view.state.tr.setSelection(TextSelection.create(this.view.state.doc, pos + this.node.nodeSize - 1)),
      );
      this.view.focus();
    });

    this.dom.append(tooltip, panel, this.preview);
  }

  update(node: PMNode, decorations: readonly Decoration[]): boolean {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.dom.classList.toggle("md-rawblock-on-edit", decorations.some((d) => Boolean(d.spec.focus)));
    this.preview.textContent = node.textContent || " ";
    return true;
  }

  stopEvent(event: Event): boolean {
    return this.preview.contains(event.target as Node);
  }

  ignoreMutation(mutation: MutationRecord | { type: "selection"; target: Node }): boolean {
    return !this.contentDOM.contains(mutation.target);
  }
}

// ---- Table of Contents (`[TOC]`) ----

interface Heading {
  level: number;
  text: string;
  pos: number;
}

interface Outline {
  list: Heading[];
  signature: string;
}

const outlines = new WeakMap<PMNode, Outline>();

function outline(doc: PMNode): Outline {
  let out = outlines.get(doc);
  if (!out) {
    const list: Heading[] = [];
    doc.forEach((node, pos) => {
      if (node.type.name === "heading") list.push({ level: Number(node.attrs.level), text: node.textContent, pos });
    });
    out = { list, signature: list.map((h) => `${h.level}${h.text}`).join("\n") };
    outlines.set(doc, out);
  }
  return out;
}

class TocView implements NodeView {
  dom: HTMLElement;
  private signature = "";

  constructor(private view: EditorView) {
    this.dom = document.createElement("div");
    this.dom.className = "md-toc md-end-block";
    this.dom.setAttribute("mdtype", "toc");
    this.dom.contentEditable = "false";
    this.render();
  }

  render(): void {
    const { list, signature } = outline(this.view.state.doc);
    if (signature === this.signature) return;
    this.signature = signature;
    const content = document.createElement("p");
    content.className = "md-toc-content";
    content.setAttribute("role", "list");
    for (const [i, h] of list.entries()) {
      const item = document.createElement("span");
      item.className = `md-toc-item md-toc-h${h.level}`;
      item.setAttribute("role", "listitem");
      const a = document.createElement("a");
      a.className = "md-toc-inner";
      a.textContent = h.text;
      a.addEventListener("mousedown", (e) => {
        e.preventDefault();
        const at = outline(this.view.state.doc).list[i];
        const dom = at && (this.view.nodeDOM(at.pos) as HTMLElement | null);
        dom?.scrollIntoView({ block: "start" });
      });
      item.append(a);
      content.append(item);
    }
    this.dom.replaceChildren(content);
  }

  stopEvent(): boolean {
    return true;
  }

  ignoreMutation(): boolean {
    return true;
  }
}

const tocViews = new Set<TocView>();

export const tocPlugin = new Plugin({
  key: new PluginKey("jotter-toc"),
  view: () => ({
    update: (view, prev) => {
      if (view.state.doc !== prev.doc) for (const t of tocViews) t.render();
    },
  }),
});

// ---- Images ----

const imageSources = new WeakMap<HTMLImageElement, string>();

export function imageSource(img: HTMLImageElement): string | undefined {
  return imageSources.get(img);
}

export function imageMarkdown(attrs: { src: string; alt: string; title: string }): string {
  const src = /[\s()<>]/.test(attrs.src) ? `<${attrs.src}>` : attrs.src;
  const title = attrs.title ? ` "${attrs.title.replace(/"/g, '\\"')}"` : "";
  return `![${attrs.alt}](${src}${title})`;
}

export function parseImageMarkdown(text: string): { src: string; alt: string; title: string } | null {
  const m = /^!\[((?:[^\]\\]|\\.)*)\]\(\s*(?:<([^>]*)>|([^\s()]*))(?:\s+"((?:[^"\\]|\\.)*)")?\s*\)$/.exec(
    text.trim(),
  );
  if (!m) return null;
  return { alt: m[1], src: m[2] ?? m[3] ?? "", title: (m[4] ?? "").replace(/\\"/g, '"') };
}

class ImageView implements NodeView {
  dom: HTMLElement;
  private source: HTMLElement;
  private img: HTMLImageElement;

  constructor(
    private node: PMNode,
    private view: EditorView,
    private getPos: () => number | undefined,
    private ctx: ViewContext,
  ) {
    this.dom = document.createElement("span");
    this.dom.className = "md-image";
    this.dom.setAttribute("md-inline", "image");
    this.dom.contentEditable = "false";
    this.source = document.createElement("span");
    this.source.className = "md-meta md-image-src";
    this.source.contentEditable = this.view.editable ? "plaintext-only" : "false";
    this.source.spellcheck = false;
    this.img = document.createElement("img");
    this.img.setAttribute("loading", "lazy");
    this.img.setAttribute("decoding", "async");
    this.dom.append(this.source, this.img);
    this.source.addEventListener("beforeinput", (e) => {
      if (!this.view.editable) e.preventDefault();
    });
    this.source.addEventListener("focus", () => {
      if (!this.view.editable) {
        this.source.contentEditable = "false";
        this.source.blur();
      }
    });
    this.source.addEventListener("input", () => this.write());
    this.source.addEventListener("keydown", (e) => this.keydown(e));
    this.img.addEventListener("mousedown", (e) => this.select(e));
    this.sync();
  }

  private attrs() {
    return {
      src: String(this.node.attrs.src ?? ""),
      alt: String(this.node.attrs.alt ?? ""),
      title: String(this.node.attrs.title ?? ""),
    };
  }

  private sync(): void {
    this.source.contentEditable = this.view.editable ? "plaintext-only" : "false";
    const attrs = this.attrs();
    if (document.activeElement !== this.source) this.source.textContent = imageMarkdown(attrs);
    const url = attrs.src ? this.ctx.assetUrl(attrs.src) : "";
    if (this.img.getAttribute("src") !== url) {
      this.dom.classList.remove("md-img-loaded", "md-img-error");
      if (url) this.img.src = url;
      else this.img.removeAttribute("src");
    }
    if (!url) this.dom.classList.add("md-img-error");
    imageSources.set(this.img, attrs.src);
    this.img.alt = attrs.alt;
    if (attrs.title) this.img.title = attrs.title;
    else this.img.removeAttribute("title");
    this.img.onload = () => {
      this.dom.classList.remove("md-img-error");
      this.dom.classList.add("md-img-loaded");
    };
    this.img.onerror = () => this.dom.classList.add("md-img-error");
  }

  private write(): void {
    if (!this.view.editable) return;
    const next = parseImageMarkdown(this.source.textContent ?? "");
    const pos = this.getPos();
    if (!next || pos === undefined) return;
    const prev = this.attrs();
    if (next.src === prev.src && next.alt === prev.alt && next.title === prev.title) return;
    const tr = this.view.state.tr.setNodeMarkup(pos, null, next);
    this.view.dispatch(tr.setSelection(NodeSelection.create(tr.doc, pos)));
  }

  private select(e: MouseEvent): void {
    if (e.button !== 0 || !this.view.editable) return;
    const pos = this.getPos();
    if (pos === undefined) return;
    e.preventDefault();
    this.view.dispatch(this.view.state.tr.setSelection(NodeSelection.create(this.view.state.doc, pos)));
    this.focusSource();
  }

  private focusSource(): void {
    if (!this.view.editable || document.activeElement === this.source) return;
    this.source.focus();
    const text = this.source.firstChild;
    const range = document.createRange();
    if (text && !this.node.attrs.alt && !this.node.attrs.src) {
      range.setStart(text, 2);
      range.collapse(true);
    } else {
      range.selectNodeContents(this.source);
      range.collapse(false);
    }
    const sel = window.getSelection();
    sel?.removeAllRanges();
    sel?.addRange(range);
  }

  private keydown(e: KeyboardEvent): void {
    const sel = window.getSelection();
    const len = this.source.textContent?.length ?? 0;
    const at = sel && sel.isCollapsed && this.source.contains(sel.anchorNode) ? sel.anchorOffset : -1;
    let side: -1 | 1 | 0 = 0;
    if (e.key === "Enter" || e.key === "Escape" || e.key === "ArrowDown") side = 1;
    else if (e.key === "ArrowUp" || (e.key === "ArrowLeft" && at === 0)) side = -1;
    else if (e.key === "ArrowRight" && at === len) side = 1;
    if (!side) return;
    e.preventDefault();
    const pos = this.getPos();
    if (pos === undefined) return;
    const { doc } = this.view.state;
    this.view.dispatch(this.view.state.tr.setSelection(TextSelection.create(doc, side > 0 ? pos + 1 : pos)));
    this.view.focus();
  }

  update(node: PMNode): boolean {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.sync();
    return true;
  }

  selectNode(): void {
    this.source.contentEditable = this.view.editable ? "plaintext-only" : "false";
    this.dom.classList.add("md-expand");
    if (!this.view.editable) return;
    requestAnimationFrame(() => {
      if (this.view.editable && this.dom.classList.contains("md-expand")) this.focusSource();
    });
  }

  deselectNode(): void {
    this.dom.classList.remove("md-expand");
    if (document.activeElement !== this.source) this.source.textContent = imageMarkdown(this.attrs());
  }

  stopEvent(event: Event): boolean {
    return this.source.contains(event.target as Node);
  }

  ignoreMutation(): boolean {
    return true;
  }
}

export function nodeViews(ctx: ViewContext): Record<string, NodeViewConstructor> {
  return {
    toc: (_node, view) => {
      const t = new TocView(view);
      tocViews.add(t);
      return Object.assign(t, { destroy: () => tocViews.delete(t) });
    },
    image: (node, view, getPos) => new ImageView(node, view, getPos, ctx),
    code_block: (node, view, getPos, decorations) => new FenceView(node, view, getPos, decorations),
    math_block: (node, view, getPos, decorations, innerDecorations) =>
      registeredHooks.math_block
        ? registeredHooks.math_block(node, view, getPos, decorations, innerDecorations)
        : new MathBlockFallbackView(node, view, getPos, decorations),
    math_inline: (node, view, getPos, decorations, innerDecorations) =>
      registeredHooks.math_inline
        ? registeredHooks.math_inline(node, view, getPos, decorations, innerDecorations)
        : new MathInlineFallbackView(node, view, getPos),
    html_block: (node, view, getPos, decorations) =>
      new HtmlBlockView(node, view, getPos, decorations, (src) => ctx.assetUrl(src)),
    html_inline: (node) => new HtmlInlineView(node, (src) => ctx.assetUrl(src)),
    table: (node, view, _getPos, decorations) => new TableView(node, view, decorations),
    blockquote: (node) => new QuoteView(node),
  };
}
