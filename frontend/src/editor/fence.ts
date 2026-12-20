// Code fence view with Typora 1's `.md-fences` + `.CodeMirror.cm-s-inner` structure,
// editable language tooltip, CodeMirror 5 `runMode` syntax highlighting plugin, and a
// clean diagram panel hook point for Task 8 (`mermaid` / `flowchart.js`).
//
// Adapted from Marpora (`web/src/editor/fence.ts`, `web/src/editor/highlight.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import type { Node as PMNode } from "prosemirror-model";
import { Plugin, PluginKey, TextSelection } from "prosemirror-state";
import { Decoration, DecorationSet, type EditorView, type NodeView, type ViewMutationRecord } from "prosemirror-view";
import { type CodeMirrorStatic, codemirror, loadMode, modeInfo } from "../cm";
import { changedRanges } from "./blockwise";
import { isFocused } from "./focus";
import { langOf } from "./schema";

export interface DiagramPanelHandle {
  panel: HTMLElement;
  set(lang: string, source: string): void;
  setFocused(focused: boolean): void;
  destroy(): void;
}

export type DiagramPanelFactory = (
  host: HTMLElement,
  lang: string,
  source: string,
) => DiagramPanelHandle | null;

const DIAGRAM_LANGS = new Set(["mermaid", "flow", "flowchart", "sequence", "sequence-diagrams"]);

export function isDiagramLang(lang: string): boolean {
  return DIAGRAM_LANGS.has(lang.trim().toLowerCase());
}

let diagramFactory: DiagramPanelFactory | null = null;

/** Register Task 8's diagram renderer factory (`mermaid` / `flowchart.js`). */
export function setDiagramPanelFactory(factory: DiagramPanelFactory | null): void {
  diagramFactory = factory;
}

export function getDiagramPanelFactory(): DiagramPanelFactory | null {
  return diagramFactory;
}

export class FenceView implements NodeView {
  dom: HTMLElement;
  contentDOM: HTMLElement;
  private cm: HTMLElement;
  private input: HTMLElement;
  private diagram: DiagramPanelHandle | null = null;
  private diagramLang = "";
  private focused: boolean;

  constructor(
    private node: PMNode,
    private view: EditorView,
    private getPos: () => number | undefined,
    decorations: readonly Decoration[],
  ) {
    this.focused = isFocused(decorations);
    this.dom = document.createElement("pre");
    this.dom.className = "md-fences md-end-block ty-contain-cm";
    this.dom.setAttribute("mdtype", "fences");
    this.dom.spellcheck = false;

    this.cm = document.createElement("div");
    this.cm.className = "CodeMirror cm-s-inner";
    const lines = document.createElement("div");
    lines.className = "CodeMirror-lines";
    this.contentDOM = document.createElement("div");
    this.contentDOM.className = "CodeMirror-code";
    lines.append(this.contentDOM);
    this.cm.append(lines);

    const tooltip = document.createElement("div");
    tooltip.className = "code-tooltip md-fences-tooltip";
    tooltip.contentEditable = "false";
    this.input = document.createElement("span");
    this.input.className = "ty-input ty-cm-lang-input";
    this.input.contentEditable = this.view.editable ? "plaintext-only" : "false";
    this.input.setAttribute("placeholder", "Enter language");
    this.input.spellcheck = false;
    this.input.addEventListener("beforeinput", (e) => {
      if (!this.view.editable) e.preventDefault();
    });
    this.input.addEventListener("focus", () => {
      if (!this.view.editable) {
        this.input.contentEditable = "false";
        this.input.blur();
      }
    });
    this.input.addEventListener("input", () => this.setInfo(this.input.textContent ?? ""));
    this.input.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === "Escape" || e.key === "ArrowUp") {
        e.preventDefault();
        this.focusCode();
      }
    });
    tooltip.append(this.input);

    this.dom.append(this.cm, tooltip);
    this.dom.addEventListener("mousedown", (e) => {
      if (e.button !== 0 || !this.diagram?.panel.contains(e.target as Node)) return;
      e.preventDefault();
      this.focusCode();
    });
    this.render();
  }

  private render(): void {
    this.input.contentEditable = this.view.editable ? "plaintext-only" : "false";
    const lang = langOf(this.node);
    this.dom.setAttribute("lang", lang);
    this.cm.setAttribute("lang", lang);
    if (document.activeElement !== this.input) {
      this.input.textContent = String(this.node.attrs.info ?? "");
    }
    const wantsDiagram = isDiagramLang(lang) && diagramFactory !== null;
    if (wantsDiagram && this.diagram && this.diagramLang === lang) {
      this.diagram.set(lang, this.node.textContent);
    } else if (wantsDiagram) {
      this.diagram?.destroy();
      this.diagram = diagramFactory!(this.dom, lang, this.node.textContent);
      this.diagramLang = this.diagram ? lang : "";
    } else if (this.diagram) {
      this.diagram.destroy();
      this.diagram = null;
      this.diagramLang = "";
    }
    this.dom.classList.toggle("md-fences-advanced", this.diagram !== null);
    this.dom.classList.toggle("md-diagram", this.diagram !== null);
    this.diagram?.setFocused(this.focused);
  }

  private setInfo(info: string): void {
    if (!this.view.editable) return;
    const pos = this.getPos();
    if (pos === undefined) return;
    this.view.dispatch(this.view.state.tr.setNodeAttribute(pos, "info", info.trim()));
  }

  private focusCode(): void {
    const pos = this.getPos();
    if (pos === undefined) return;
    const end = pos + this.node.nodeSize - 1;
    this.view.dispatch(this.view.state.tr.setSelection(TextSelection.create(this.view.state.doc, end)));
    this.view.focus();
  }

  update(node: PMNode, decorations: readonly Decoration[]): boolean {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.focused = isFocused(decorations);
    this.render();
    return true;
  }

  stopEvent(event: Event): boolean {
    const target = event.target as Node;
    return this.input.contains(target) || Boolean(this.diagram?.panel.contains(target));
  }

  ignoreMutation(m: ViewMutationRecord): boolean {
    return !this.contentDOM.contains(m.target);
  }

  destroy(): void {
    this.diagram?.destroy();
  }
}

// ---- CodeMirror 5 runMode syntax highlighting for code fences & math blocks ----

const highlightKey = new PluginKey<DecorationSet>("jotter-highlight");
const modesChanged = "jotter-highlight-modes";

let cmInstance: CodeMirrorStatic | null = null;
const specs = new Map<string, string | null>();
let pendingView: EditorView | null = null;
const loadedBatch = new Set<string>();
let batchTimer: ReturnType<typeof setTimeout> | null = null;

interface TokenSpan {
  offset: number;
  len: number;
  cls: string;
}

const tokenCache = new WeakMap<PMNode, { spec: string; tokens: TokenSpan[] }>();

function flushLoadedModes(): void {
  batchTimer = null;
  if (!loadedBatch.size) return;
  const langs = new Set(loadedBatch);
  loadedBatch.clear();
  const view = pendingView;
  if (view && !view.isDestroyed) {
    view.dispatch(view.state.tr.setMeta(modesChanged, langs).setMeta("addToHistory", false));
  }
}

function requestMode(lang: string): void {
  if (specs.has(lang)) return;
  specs.set(lang, null);
  void (async () => {
    try {
      cmInstance ??= await codemirror();
      const info = modeInfo(cmInstance, lang);
      if (!info) return;
      specs.set(lang, await loadMode(info));
    } catch (e) {
      console.warn(`[jotter] no highlighting for ${lang}:`, e);
      return;
    }
    loadedBatch.add(lang);
    if (!batchTimer) batchTimer = setTimeout(flushLoadedModes, 0);
  })();
}

function langFor(node: PMNode): string | null {
  if (node.type.name === "code_block") return langOf(node);
  if (node.type.name === "math_block") return "latex";
  return null;
}

function fenceDecorations(node: PMNode, pos: number): Decoration[] {
  const lang = langFor(node);
  if (!lang) return [];
  const spec = specs.get(lang);
  if (spec === undefined) requestMode(lang);
  if (!spec || !cmInstance) return [];

  let cached = tokenCache.get(node);
  if (!cached || cached.spec !== spec) {
    const tokens: TokenSpan[] = [];
    let offset = 0;
    cmInstance.runMode(node.textContent, spec, (text, style) => {
      if (style) {
        const cls = style
          .split(" ")
          .filter(Boolean)
          .map((s) => `cm-${s}`)
          .join(" ");
        tokens.push({ offset, len: text.length, cls });
      }
      offset += text.length;
    });
    cached = { spec, tokens };
    tokenCache.set(node, cached);
  }

  const base = pos + 1;
  return cached.tokens.map((t) => Decoration.inline(base + t.offset, base + t.offset + t.len, { class: t.cls }));
}

function buildHighlights(doc: PMNode): DecorationSet {
  const decos: Decoration[] = [];
  doc.nodesBetween(0, doc.content.size, (node, pos) => {
    if (langFor(node) !== null) {
      decos.push(...fenceDecorations(node, pos));
      return false;
    }
    return !node.isTextblock;
  });
  return DecorationSet.create(doc, decos);
}

export const highlightPlugin = new Plugin<DecorationSet>({
  key: highlightKey,
  state: {
    init: (_, state) => buildHighlights(state.doc),
    apply(tr, set) {
      const loaded = tr.getMeta(modesChanged) as Set<string> | boolean | undefined;
      if (loaded) {
        if (loaded === true) return buildHighlights(tr.doc);
        let next = tr.docChanged ? set.map(tr.mapping, tr.doc) : set;
        tr.doc.nodesBetween(0, tr.doc.content.size, (node, pos) => {
          const lang = langFor(node);
          if (lang !== null) {
            if (loaded.has(lang)) {
              const end = pos + node.nodeSize;
              next = next.remove(next.find(pos, end)).add(tr.doc, fenceDecorations(node, pos));
            }
            return false;
          }
          return !node.isTextblock;
        });
        return next;
      }
      if (!tr.docChanged) return set;
      let next = set.map(tr.mapping, tr.doc);
      for (const [from, to] of changedRanges(tr)) {
        const fences: { node: PMNode; pos: number }[] = [];
        tr.doc.nodesBetween(from, Math.min(to, tr.doc.content.size), (node, pos) => {
          if (langFor(node) !== null) {
            fences.push({ node, pos });
            return false;
          }
          return !node.isTextblock;
        });
        for (const { node, pos } of fences) {
          const end = pos + node.nodeSize;
          next = next.remove(next.find(pos, end)).add(tr.doc, fenceDecorations(node, pos));
        }
      }
      return next;
    },
  },
  props: {
    decorations: (state) => highlightKey.getState(state),
  },
  view(view) {
    pendingView = view;
    return {
      destroy() {
        if (pendingView === view) pendingView = null;
      },
    };
  },
});
