// `$$` display math blocks with Typora 1 markup: centered rendered SVG formula,
// and while the caret is inside, an editing panel with TeX source between `$$`
// lines above a live preview tooltip.
//
// The TeX lives in the ProseMirror node's text content so editing, undo, and
// canonical sync work identically to code blocks. `mathPlugin` marks the active
// block with `.md-rawblock-on-edit` and renders all blocks in document order so
// equation numbering continues across blocks.
//
// Adapted from Marpora (`web/src/editor/mathblock.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import type { Node as PMNode } from "prosemirror-model";
import { type EditorState, Plugin, PluginKey, Selection, TextSelection } from "prosemirror-state";
import {
  Decoration,
  DecorationSet,
  type EditorView,
  type NodeView,
  type ViewMutationRecord,
} from "prosemirror-view";
import { effectiveAutoNumber, renderTex } from "../math";

const EDITING = "md-rawblock-on-edit";

function el(tag: string, cls: string, text?: string): HTMLElement {
  const node = document.createElement(tag);
  node.className = cls;
  if (text !== undefined) node.textContent = text;
  return node;
}

/** Non-editable chrome inside the NodeView ignored by ProseMirror. */
function control(tag: string, cls: string, text?: string): HTMLElement {
  const node = el(tag, cls, text);
  node.contentEditable = "false";
  return node;
}

const ICON_CODE =
  '<svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M5.5 4 1.5 8l4 4M10.5 4l4 4-4 4"/></svg>';
const ICON_OK =
  '<svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.8"><path d="m2.5 8.5 3.5 3.5 7.5-8"/></svg>';

const views = new Set<MathBlockView>();
const pendingViews = new Map<Element, MathBlockView>();
const observers = new Map<Element | null, IntersectionObserver>();
const FRAME_BUDGET_MS = 12;

function getObserver(dom: Element): IntersectionObserver | null {
  if (typeof IntersectionObserver === "undefined") return null;
  const root = dom.closest("content");
  let obs = observers.get(root);
  if (!obs || !(obs instanceof IntersectionObserver)) {
    obs = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) pendingViews.get(entry.target)?.reveal();
        }
      },
      { root, rootMargin: "800px 0px" },
    );
    observers.set(root, obs);
  }
  return obs;
}

function isEditing(decorations: readonly Decoration[]): boolean {
  return decorations.some((d) => Boolean(d.spec.mathEditing));
}

export class MathBlockView implements NodeView {
  dom: HTMLElement;
  contentDOM: HTMLElement;
  private container: HTMLElement;
  private preview: HTMLElement;
  private editing = false;
  private near = false;
  private observer: IntersectionObserver | null = null;
  /** Rendered `mjx-container`, moved between the collapsed display and edit preview. */
  private formula: HTMLElement | null = null;
  /** Cache key of `formula`: starting equation number + TeX source. */
  private shown = "";
  /** Cached next equation number returned for `shown` so unchanged blocks skip `renderTex`. */
  private nextNumber: number | null = null;

  constructor(
    public node: PMNode,
    private view: EditorView,
    readonly getPos: () => number | undefined,
    decorations: readonly Decoration[],
  ) {
    this.editing = isEditing(decorations);
    this.dom = el("div", "mathjax-block md-end-block md-math-block md-rawblock");
    this.dom.setAttribute("mdtype", "math_block");
    this.dom.spellcheck = false;

    const tooltip = control("div", "md-rawblock-tooltip md-rawblock-control");
    tooltip.append(el("span", "md-rawblock-tooltip-name", "Math"));
    const editBtn = el("span", "md-rawblock-tooltip-btn md-rawblock-tooltip-edit-btn");
    editBtn.setAttribute("ty-hint", "Edit");
    editBtn.innerHTML = ICON_CODE;
    const okBtn = el("span", "md-rawblock-tooltip-btn md-rawblock-tooltip-ok-btn");
    okBtn.setAttribute("ty-hint", "Finish Editing");
    okBtn.innerHTML = ICON_OK;
    tooltip.append(editBtn, okBtn);
    editBtn.addEventListener("mousedown", (e) => this.click(e, "end"));
    okBtn.addEventListener("mousedown", (e) => this.click(e, "after"));

    this.container = control("div", "md-rawblock-container md-math-container");
    this.container.tabIndex = -1;
    this.container.addEventListener("mousedown", (e) => this.click(e, "end"));

    const panel = el("div", "md-mathblock-panel md-rawblock-panel");
    const input = el("div", "md-rawblock-control md-rawblock-input md-mathblock-input");
    const cm = el("div", "CodeMirror cm-s-inner cm-s-null-scroll");
    const lines = el("div", "CodeMirror-lines");
    this.contentDOM = el("div", "CodeMirror-code");
    lines.append(this.contentDOM);
    cm.append(lines);
    input.append(cm);

    const tip = control("div", "code-tooltip");
    this.preview = el("div", "md-mathjax-preview");
    tip.append(this.preview);
    panel.append(
      control("div", "md-rawblock-control md-rawblock-before", "$$"),
      input,
      control("div", "md-rawblock-control md-rawblock-after", "$$"),
      tip,
    );

    this.dom.append(tooltip, this.container, panel);
    this.showSource();
    views.add(this);

    if (this.editing || typeof IntersectionObserver === "undefined") {
      this.near = true;
      renderer.schedule(0);
    } else {
      pendingViews.set(this.dom, this);
      const attach = () => {
        if (!views.has(this) || this.near) return;
        this.observer = getObserver(this.dom);
        if (this.observer) this.observer.observe(this.dom);
        else this.reveal();
      };
      if (this.dom.isConnected) attach();
      else if (typeof requestAnimationFrame !== "undefined") requestAnimationFrame(attach);
      else queueMicrotask(attach);
    }
  }

  get tex(): string {
    return this.node.textContent;
  }

  get isNear(): boolean {
    return this.near || this.editing;
  }

  reveal(): void {
    if (this.near) return;
    this.near = true;
    this.unobserve();
    renderer.schedule(0);
  }

  invalidate(): void {
    this.shown = "";
    this.nextNumber = null;
  }

  private unobserve(): void {
    pendingViews.delete(this.dom);
    this.observer?.unobserve(this.dom);
    this.observer = null;
  }

  /** Dimmed TeX source shown briefly before MathJax completes its first render. */
  private showSource(): void {
    this.container.classList.add("math-jax-preprocess");
    this.container.replaceChildren(
      "$$",
      document.createElement("br"),
      this.tex,
      document.createElement("br"),
      "$$",
    );
  }

  /** Return cached next equation number if this exact `(start, tex)` is already rendered. */
  cachedNext(start: number): number | null {
    const key = `${effectiveAutoNumber() ? start : "d"}\0${this.tex}`;
    return key === this.shown ? this.nextNumber : null;
  }

  /** Render this block with display equations numbered starting at `start`. */
  async render(start: number): Promise<number> {
    const tex = this.tex;
    const key = `${effectiveAutoNumber() ? start : "d"}\0${tex}`;
    if (key === this.shown && this.nextNumber !== null) {
      return this.nextNumber;
    }
    const out = await renderTex(tex, true, start);
    if (key !== this.shown && tex === this.tex) {
      this.shown = key;
      this.nextNumber = out.next;
      this.formula = out.node.cloneNode(true) as HTMLElement;
      this.container.classList.remove("math-jax-preprocess");
      (this.editing ? this.preview : this.container).replaceChildren(this.formula);
    } else if (tex === this.tex) {
      this.nextNumber = out.next;
    }
    return out.next;
  }

  private setEditing(editing: boolean): void {
    if (editing === this.editing) return;
    this.editing = editing;
    if (editing && !this.near) {
      this.reveal();
    }
    if (this.formula) {
      (editing ? this.preview : this.container).replaceChildren(this.formula);
    }
  }

  private click(e: MouseEvent, where: "end" | "after"): void {
    if (e.button !== 0 || !this.view.editable) return;
    e.preventDefault();
    const pos = this.getPos();
    if (pos === undefined) return;
    const { state } = this.view;
    const end = pos + this.node.nodeSize;
    const sel =
      where === "end"
        ? TextSelection.create(state.doc, end - 1)
        : (Selection.findFrom(state.doc.resolve(end), 1, true) ?? Selection.atEnd(state.doc));
    this.view.dispatch(state.tr.setSelection(sel).scrollIntoView());
    this.view.focus();
  }

  update(node: PMNode, decorations: readonly Decoration[]): boolean {
    if (node.type !== this.node.type) return false;
    const changed = node.textContent !== this.node.textContent;
    this.node = node;
    this.setEditing(isEditing(decorations));
    if (!this.formula) this.showSource();
    if (changed) {
      this.nextNumber = null;
      if (this.isNear) renderer.schedule(100);
    }
    return true;
  }

  stopEvent(event: Event): boolean {
    return !this.contentDOM.contains(event.target as Node);
  }

  ignoreMutation(m: ViewMutationRecord): boolean {
    return !this.contentDOM.contains(m.target);
  }

  destroy(): void {
    this.unobserve();
    views.delete(this);
  }
}

/**
 * Renders visible/near-viewport display math blocks in document order, yielding
 * between blocks to stay responsive on documents with many equations.
 *
 * When auto-numbering is enabled, blocks *below* the last visible block are
 * deferred because equation numbers flow strictly top-to-bottom. When disabled,
 * only intersecting blocks render at all.
 */
class MathBlockRenderer {
  private timer: ReturnType<typeof setTimeout> | null = null;
  private running = false;
  private again = false;
  private waiting: (() => void)[] = [];

  idle(): Promise<void> {
    if (!this.timer && !this.running) return Promise.resolve();
    return new Promise((resolve) => this.waiting.push(resolve));
  }

  schedule(delay: number): void {
    if (this.timer) clearTimeout(this.timer);
    this.timer = setTimeout(() => {
      this.timer = null;
      void this.run();
    }, delay);
  }

  private async run(): Promise<void> {
    if (this.running) {
      this.again = true;
      return;
    }
    this.running = true;
    try {
      const ordered = [...views]
        .map((v) => ({ v, pos: v.getPos() }))
        .filter((entry): entry is { v: MathBlockView; pos: number } => entry.pos !== undefined)
        .sort((a, b) => a.pos - b.pos);

      const numbered = effectiveAutoNumber();
      let toRender: MathBlockView[];
      if (numbered) {
        let lastNear = -1;
        for (let i = ordered.length - 1; i >= 0; i--) {
          if (ordered[i].v.isNear) {
            lastNear = i;
            break;
          }
        }
        toRender = lastNear >= 0 ? ordered.slice(0, lastNear + 1).map((e) => e.v) : [];
      } else {
        toRender = ordered.filter((e) => e.v.isNear).map((e) => e.v);
      }

      let start = 1;
      let sliceStart = typeof performance !== "undefined" ? performance.now() : 0;
      for (const v of toRender) {
        if (!views.has(v)) continue;
        const cached = v.cachedNext(start);
        if (cached !== null) {
          start = cached;
          continue;
        }
        if (typeof performance !== "undefined" && performance.now() - sliceStart >= FRAME_BUDGET_MS) {
          await new Promise<void>((resolve) => setTimeout(resolve, 0));
          sliceStart = performance.now();
          if (!views.has(v)) continue;
        }
        try {
          start = await v.render(start);
        } catch (err) {
          console.warn("[jotter] math block render failed:", err);
        }
      }
    } finally {
      this.running = false;
      if (this.again) {
        this.again = false;
        void this.run();
      } else if (!this.timer) {
        for (const resolve of this.waiting.splice(0)) resolve();
      }
    }
  }
}

const renderer = new MathBlockRenderer();

/** Resolves once all pending math block renders have completed. */
export function mathBlocksIdle(): Promise<void> {
  return renderer.idle();
}

/** Immediately mark all mounted display math blocks as near and queue rendering. */
export function revealAllMathBlocks(): void {
  for (const v of views) v.reveal();
}

/** Re-render all visible display math blocks (e.g. after a setting change). */
export function refreshMathBlocks(): void {
  for (const v of views) v.invalidate();
  renderer.schedule(0);
}

const mathPluginKey = new PluginKey("jotter-math");

function editingDecoration(state: EditorState): DecorationSet {
  const { $head } = state.selection;
  for (let d = $head.depth; d > 0; d--) {
    if ($head.node(d).type.name === "math_block") {
      const from = $head.before(d);
      return DecorationSet.create(state.doc, [
        Decoration.node(
          from,
          from + $head.node(d).nodeSize,
          { class: EDITING },
          { mathEditing: true },
        ),
      ]);
    }
  }
  return DecorationSet.empty;
}

export const mathPlugin = new Plugin({
  key: mathPluginKey,
  props: {
    decorations: editingDecoration,
  },
  view() {
    renderer.schedule(0);
    return {
      update(view, prev) {
        if (view.state.doc !== prev.doc) renderer.schedule(100);
      },
    };
  },
});
