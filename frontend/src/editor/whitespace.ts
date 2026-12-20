// Whitespace and line-break view toggles matching Typora 1.
//
// Adapted from Marpora (`web/src/editor/whitespace.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import type { Node as PMNode } from "prosemirror-model";
import { Plugin, PluginKey } from "prosemirror-state";
import { Decoration, DecorationSet, type EditorView } from "prosemirror-view";
import { buildAll, changedRanges, rebuild } from "./blockwise";

export interface Whitespace {
  indentFirstLine: boolean;
  ignoreLineBreak: boolean;
}

interface WhitespaceState {
  value: Whitespace;
  decos: DecorationSet;
}

const key = new PluginKey<WhitespaceState>("jotter-whitespace");

function space(): HTMLElement {
  const el = document.createElement("span");
  el.className = "md-softbreak-space";
  el.textContent = " ";
  return el;
}

function softBreakDecorations(doc: PMNode, from: number, to: number): Decoration[] {
  const decos: Decoration[] = [];
  doc.nodesBetween(from, to, (node, pos) => {
    if (node.type.name === "soft_break") decos.push(Decoration.widget(pos, space, { side: -1, key: "sb" }));
    return !node.isLeaf;
  });
  return decos;
}

export const whitespacePlugin = new Plugin<WhitespaceState>({
  key,
  state: {
    init: () => ({
      value: { indentFirstLine: false, ignoreLineBreak: false },
      decos: DecorationSet.empty,
    }),
    apply(tr, prev) {
      const meta = tr.getMeta(key) as Whitespace | undefined;
      const value = meta ?? prev.value;
      if (!value.ignoreLineBreak) {
        return meta ? { value, decos: DecorationSet.empty } : prev;
      }
      if (meta && !prev.value.ignoreLineBreak) {
        return { value, decos: buildAll(tr.doc, softBreakDecorations) };
      }
      if (!tr.docChanged) {
        return meta ? { value, decos: prev.decos } : prev;
      }
      return { value, decos: rebuild(prev.decos, tr, changedRanges(tr), softBreakDecorations) };
    },
  },
  props: {
    attributes(state): Record<string, string> {
      return key.getState(state)?.value.indentFirstLine ? { class: "first-line-indent" } : {};
    },
    decorations(state) {
      return key.getState(state)?.decos ?? DecorationSet.empty;
    },
  },
});

export function setWhitespace(view: EditorView, value: Whitespace): void {
  const now = key.getState(view.state)?.value;
  if (now?.indentFirstLine !== value.indentFirstLine || now?.ignoreLineBreak !== value.ignoreLineBreak) {
    view.dispatch(view.state.tr.setMeta(key, value).setMeta("addToHistory", false));
  }
}
