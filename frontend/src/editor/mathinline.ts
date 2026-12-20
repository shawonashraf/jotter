// Inline `$...$` math NodeView with Typora 1 markup: renders live SVG inline,
// and when selected or entered, reveals `$...$` source with a floating live SVG
// preview tooltip directly below. Collapses seamlessly on blur/deselect.
//
// The node is an atom whose TeX lives in `attrs.tex`; the editable source box
// sits outside ProseMirror content and dispatches attribute updates back.
//
// Adapted from Marpora (`web/src/editor/mathinline.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import type { Node as PMNode } from "prosemirror-model";
import { NodeSelection, Selection, TextSelection } from "prosemirror-state";
import type { EditorView, NodeView } from "prosemirror-view";
import { renderTex } from "../math";

const waiting = new Map<Element, InlineMathView>();

const observer =
  typeof IntersectionObserver === "undefined"
    ? null
    : new IntersectionObserver(
        (entries) => {
          for (const entry of entries) {
            if (entry.isIntersecting) waiting.get(entry.target)?.reveal();
          }
        },
        { rootMargin: "800px 0px" },
      );

/** Immediately render all deferred inline math formulas. */
export function revealAllInlineMath(): void {
  for (const view of [...waiting.values()]) view.reveal();
}

function meta(side: "before" | "after"): HTMLElement {
  const span = document.createElement("span");
  span.className = `md-meta md-${side}`;
  return span;
}

export class InlineMathView implements NodeView {
  dom: HTMLElement;
  private before: HTMLElement;
  private after: HTMLElement;
  private container: HTMLElement;
  private source: HTMLElement;
  private preview: HTMLElement;
  private shown: string | null = null;
  private rendered: Node | null = null;
  private near = observer === null;

  constructor(
    private node: PMNode,
    private view: EditorView,
    private getPos: () => number | undefined,
  ) {
    this.dom = document.createElement("span");
    this.dom.className = "md-inline-math";
    this.dom.setAttribute("md-inline", "math");
    this.dom.contentEditable = "false";

    this.before = meta("before");
    this.after = meta("after");
    this.container = document.createElement("span");
    this.container.className = "md-inline-math-container";

    this.source = document.createElement("script");
    this.source.setAttribute("type", "math/tex");
    this.source.contentEditable = "plaintext-only";
    this.source.spellcheck = false;
    this.container.append(this.source);

    this.preview = document.createElement("span");
    this.preview.className = "code-tooltip md-inline-math-preview";
    this.preview.contentEditable = "false";

    this.dom.append(this.before, this.container, this.after, this.preview);
    this.dom.addEventListener("mousedown", (e) => this.select(e));
    this.source.addEventListener("input", () => this.setTex(this.source.textContent ?? ""));
    this.source.addEventListener("keydown", (e) => this.keydown(e));
    this.source.addEventListener("blur", () => this.collapseOnBlur());

    if (observer) {
      waiting.set(this.dom, this);
      observer.observe(this.dom);
    }
    this.sync();
  }

  private sync(): void {
    const tex = String(this.node.attrs.tex ?? "");
    const fence = this.node.attrs.display ? "$$" : "$";
    this.before.textContent = fence;
    this.after.textContent = fence;
    if (document.activeElement !== this.source) {
      this.source.textContent = tex;
    }
    if (this.near) void this.render(tex);
  }

  reveal(): void {
    if (this.near) return;
    this.near = true;
    this.forget();
    void this.render(String(this.node.attrs.tex ?? ""));
  }

  private forget(): void {
    waiting.delete(this.dom);
    observer?.unobserve(this.dom);
  }

  destroy(): void {
    this.forget();
  }

  private async render(tex: string): Promise<void> {
    if (tex === this.shown) return;
    const { node } = await renderTex(tex, false);
    if (tex !== String(this.node.attrs.tex ?? "")) return;
    this.shown = tex;
    this.container.querySelector("mjx-container")?.remove();
    this.container.append(node.cloneNode(true));
    this.rendered = node;
    this.fillPreview();
  }

  private fillPreview(): void {
    const expanded = this.dom.classList.contains("md-expand");
    if (expanded && this.rendered) {
      this.preview.replaceChildren(this.rendered.cloneNode(true));
    } else if (!expanded) {
      this.preview.replaceChildren();
    }
  }

  private setTex(tex: string): void {
    const pos = this.getPos();
    if (pos === undefined || tex === this.node.attrs.tex) return;
    const tr = this.view.state.tr.setNodeAttribute(pos, "tex", tex);
    this.view.dispatch(tr.setSelection(NodeSelection.create(tr.doc, pos)));
  }

  private collapseOnBlur(): void {
    if (!this.dom.classList.contains("md-expand")) return;
    const pos = this.getPos();
    const sel = this.view.state.selection;
    if (!(sel instanceof NodeSelection && pos !== undefined && sel.from === pos)) {
      this.deselectNode();
    }
  }

  private select(e: MouseEvent): void {
    if (e.button !== 0 || !this.view.editable || this.source.contains(e.target as Node)) return;
    e.preventDefault();
    const pos = this.getPos();
    if (pos === undefined) return;
    this.view.dispatch(
      this.view.state.tr.setSelection(NodeSelection.create(this.view.state.doc, pos)),
    );
    this.focusSource();
  }

  private focusSource(): void {
    if (document.activeElement === this.source || !this.view.editable) return;
    this.source.focus();
    const range = document.createRange();
    range.selectNodeContents(this.source);
    range.collapse(false);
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
    else if (e.key === "ArrowUp") side = -1;
    else if (e.key === "ArrowRight" && at === len) side = 1;
    else if (e.key === "ArrowLeft" && at === 0) side = -1;
    if (!side) return;
    e.preventDefault();
    const pos = this.getPos();
    if (pos === undefined) return;
    const { doc } = this.view.state;
    const $pos = doc.resolve(side > 0 ? pos + this.node.nodeSize : pos);
    const nextSel = $pos.parent.inlineContent
      ? TextSelection.create(doc, $pos.pos)
      : Selection.near($pos, side);
    this.view.dispatch(this.view.state.tr.setSelection(nextSel));
    this.view.focus();
  }

  update(node: PMNode): boolean {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.sync();
    return true;
  }

  selectNode(): void {
    this.dom.classList.add("md-expand");
    this.reveal();
    this.fillPreview();
    requestAnimationFrame(() => {
      if (this.dom.classList.contains("md-expand")) this.focusSource();
    });
  }

  deselectNode(): void {
    this.dom.classList.remove("md-expand");
    this.fillPreview();
  }

  stopEvent(event: Event): boolean {
    return this.source.contains(event.target as Node);
  }

  ignoreMutation(): boolean {
    return true;
  }
}
