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
import { renderTex } from "../math";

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

function isEditing(decorations: readonly Decoration[]): boolean {
  return decorations.some((d) => Boolean(d.spec.mathEditing));
}

export class MathBlockView implements NodeView {
  dom: HTMLElement;
  contentDOM: HTMLElement;
  private container: HTMLElement;
  private preview: HTMLElement;
  private editing = false;
  /** Rendered `mjx-container`, moved between the collapsed display and edit preview. */
  private formula: HTMLElement | null = null;
  /** Cache key of `formula`: starting equation number + TeX source. */
  private shown = "";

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
    renderer.schedule(0);
  }

  get tex(): string {
    return this.node.textContent;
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

  /** Render this block with display equations numbered starting at `start`. */
  async render(start: number): Promise<number> {
    const tex = this.tex;
    const key = `${start}\0${tex}`;
    const out = await renderTex(tex, true, start);
    if (key !== this.shown && tex === this.tex) {
      this.shown = key;
      this.formula = out.node.cloneNode(true) as HTMLElement;
      this.container.classList.remove("math-jax-preprocess");
      (this.editing ? this.preview : this.container).replaceChildren(this.formula);
    }
    return out.next;
  }

  private setEditing(editing: boolean): void {
    if (editing === this.editing) return;
    this.editing = editing;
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
    if (changed) renderer.schedule(100);
    return true;
  }

  stopEvent(event: Event): boolean {
    return !this.contentDOM.contains(event.target as Node);
  }

  ignoreMutation(m: ViewMutationRecord): boolean {
    return !this.contentDOM.contains(m.target);
  }

  destroy(): void {
    views.delete(this);
  }
}

/** Renders all mounted math blocks in document order for continuous numbering. */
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
      let start = 1;
      for (const { v } of ordered) {
        if (!views.has(v)) continue;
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

/** Re-render all mounted display math blocks (e.g. after a setting change). */
export function refreshMathBlocks(): void {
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
