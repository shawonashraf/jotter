// GitHub-style alerts (`> [!NOTE]` .. `> [!CAUTION]`) rendered as `.md-alert.md-alert-*`.
//
// Adapted from Marpora (`web/src/editor/alert.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { DOMSerializer, Fragment, type Node as PMNode } from "prosemirror-model";
import { type Command, Plugin, PluginKey, TextSelection } from "prosemirror-state";
import { Decoration, type DecorationSet, type NodeView } from "prosemirror-view";
import { buildAll, changedRanges, rebuild } from "./blockwise";
import { schema } from "./schema";

const n = schema.nodes;

export const ALERTS = ["note", "tip", "important", "warning", "caution"] as const;
export type AlertType = (typeof ALERTS)[number];

const MARKER = /^\[!(note|tip|important|warning|caution)\][ \t]*/i;

export function alertOf(quote: PMNode): { type: AlertType; length: number } | null {
  if (quote.type !== n.blockquote) return null;
  const first = quote.firstChild;
  const text = first?.type === n.paragraph ? first.firstChild : null;
  if (!text?.isText || text.marks.length) return null;
  const match = MARKER.exec(text.text!);
  if (!match) return null;
  const alone = match[0].length === text.text!.length;
  const next = first!.maybeChild(1);
  if (!alone || (next && !next.type.name.endsWith("_break"))) return null;
  return { type: match[1].toLowerCase() as AlertType, length: match[0].length };
}

export class QuoteView implements NodeView {
  dom: HTMLElement;
  contentDOM: HTMLElement;
  private type: AlertType | null;

  constructor(node: PMNode) {
    this.type = alertOf(node)?.type ?? null;
    if (this.type) {
      this.dom = this.contentDOM = document.createElement("div");
      this.dom.className = `md-alert md-alert-${this.type}`;
      this.dom.setAttribute("mdtype", "blockquote");
    } else {
      const { dom, contentDOM } = DOMSerializer.renderSpec(document, n.blockquote.spec.toDOM!(node));
      this.dom = dom as HTMLElement;
      this.contentDOM = contentDOM as HTMLElement;
    }
  }

  update(node: PMNode): boolean {
    return node.type === n.blockquote && (alertOf(node)?.type ?? null) === this.type;
  }
}

const SVG = "http://www.w3.org/2000/svg";

const ICONS: Record<AlertType, string> = {
  note: "M8 1.5a6.5 6.5 0 1 1 0 13 6.5 6.5 0 0 1 0-13zM8 7v4.5M8 4.5v.5",
  tip: "M5.5 11.5h5M6.5 14h3M8 1.5a4.5 4.5 0 0 0-2.5 8.2V11h5V9.7A4.5 4.5 0 0 0 8 1.5z",
  important: "M2 2.5h12v9H8.5L5 14.5v-3H2zM8 4.5v3.5M8 9.5v.5",
  warning: "M8 1.8l6.7 12H1.3zM8 6.5v3.5M8 11.5v.5",
  caution: "M5.2 1.5h5.6l3.7 3.7v5.6l-3.7 3.7H5.2l-3.7-3.7V5.2zM8 4.5v4M8 10.5v.5",
};

function label(type: AlertType): HTMLElement {
  const outer = document.createElement("span");
  outer.className = `md-alert-text md-alert-text-${type}`;
  outer.setAttribute("md-inline", "alert_text");
  outer.contentEditable = "false";
  const container = document.createElement("span");
  container.className = "md-alert-text-container";
  container.dataset.text = type;
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("width", "16");
  svg.setAttribute("height", "16");
  const path = document.createElementNS(SVG, "path");
  path.setAttribute("d", ICONS[type]);
  path.setAttribute("fill", "none");
  path.setAttribute("stroke", "currentColor");
  path.setAttribute("stroke-width", "1.4");
  path.setAttribute("stroke-linejoin", "round");
  svg.append(path);
  container.append(svg);
  outer.append(container);
  return outer;
}

function alertDecorations(doc: PMNode, from: number, to: number, head: number): Decoration[] {
  const decos: Decoration[] = [];
  doc.nodesBetween(from, to, (node, pos) => {
    if (node.type !== n.blockquote) return node.isBlock && !node.isTextblock;
    const alert = alertOf(node);
    if (alert) {
      const start = pos + 2;
      const end = start + alert.length;
      const editing = head >= start && head <= end;
      decos.push(
        Decoration.widget(start, () => label(alert.type), {
          side: -1,
          key: `alert-${alert.type}`,
          ignoreSelection: true,
        }),
        Decoration.inline(start, end, { class: editing ? "md-alert-src md-expand" : "md-alert-src" }),
      );
    }
    return true;
  });
  return decos;
}

function insideBlockquote(doc: PMNode, pos: number): boolean {
  const $pos = doc.resolve(Math.min(Math.max(pos, 0), doc.content.size));
  for (let d = $pos.depth; d > 0; d--) {
    if ($pos.node(d).type === n.blockquote) return true;
  }
  return false;
}

const alertKey = new PluginKey<DecorationSet>("jotter-alert");

export const alertPlugin = new Plugin<DecorationSet>({
  key: alertKey,
  state: {
    init: (_, state) =>
      buildAll(state.doc, (doc, from, to) => alertDecorations(doc, from, to, state.selection.head)),
    apply(tr, set, prev, state) {
      const head = state.selection.head;
      if (!tr.docChanged) {
        if (head === prev.selection.head) return set;
        if (!insideBlockquote(state.doc, prev.selection.head) && !insideBlockquote(state.doc, head)) {
          return set;
        }
        return rebuild(
          set,
          tr,
          [
            [prev.selection.head, prev.selection.head],
            [head, head],
          ],
          (doc, from, to) => alertDecorations(doc, from, to, head),
        );
      }
      const ranges = changedRanges(tr, [tr.mapping.map(prev.selection.head), head]);
      return rebuild(set, tr, ranges, (doc, from, to) => alertDecorations(doc, from, to, head));
    },
  },
  props: {
    decorations: (state) => alertKey.getState(state),
  },
});

export function setAlert(type: AlertType): Command {
  return (state, dispatch) => {
    const { $from } = state.selection;
    if (!$from.parent.isTextblock || $from.parent.type.spec.code) return false;
    let depth = $from.depth;
    while (depth > 0 && $from.node(depth).type !== n.blockquote) depth--;
    const marker = `[!${type.toUpperCase()}]`;
    if (!dispatch) return true;
    const tr = state.tr;
    if (depth > 0) {
      const quote = $from.node(depth);
      const start = $from.start(depth);
      const current = alertOf(quote);
      if (current) {
        tr.insertText(marker, start + 1, start + 1 + current.length);
      } else if (quote.firstChild?.type === n.paragraph) {
        tr.insert(start + 1, [schema.text(marker), n.soft_break.create()]);
      } else {
        tr.insert(start, n.paragraph.create(null, [schema.text(marker), n.soft_break.create()]));
      }
    } else {
      const block = $from.depth;
      const node = $from.node(block);
      const head = Fragment.from([schema.text(marker), n.soft_break.create()]);
      if (node.type === n.paragraph) {
        const before = $from.before(block);
        tr.replaceWith(
          before,
          $from.after(block),
          n.blockquote.create(null, n.paragraph.create(null, head.append(node.content))),
        );
        tr.setSelection(TextSelection.create(tr.doc, before + 2 + head.size + $from.parentOffset));
      } else {
        const after = $from.after(block);
        tr.insert(after, n.blockquote.create(null, n.paragraph.create(null, head)));
        tr.setSelection(TextSelection.create(tr.doc, after + 2 + head.size));
      }
    }
    dispatch(tr.scrollIntoView());
    return true;
  };
}
