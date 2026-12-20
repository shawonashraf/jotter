// Whitespace and line-break view toggles matching Typora 1.
//
// Adapted from Marpora (`web/src/editor/whitespace.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { Plugin, PluginKey } from "prosemirror-state";
import { Decoration, DecorationSet, type EditorView } from "prosemirror-view";

export interface Whitespace {
  indentFirstLine: boolean;
  ignoreLineBreak: boolean;
}

const key = new PluginKey<Whitespace>("jotter-whitespace");

function space(): HTMLElement {
  const el = document.createElement("span");
  el.className = "md-softbreak-space";
  el.textContent = " ";
  return el;
}

export const whitespacePlugin = new Plugin<Whitespace>({
  key,
  state: {
    init: () => ({ indentFirstLine: false, ignoreLineBreak: false }),
    apply: (tr, value) => (tr.getMeta(key) as Whitespace | undefined) ?? value,
  },
  props: {
    attributes(state): Record<string, string> {
      return key.getState(state)?.indentFirstLine ? { class: "first-line-indent" } : {};
    },
    decorations(state) {
      if (!key.getState(state)?.ignoreLineBreak) return null;
      const decos: Decoration[] = [];
      state.doc.descendants((node, pos) => {
        if (node.type.name === "soft_break") decos.push(Decoration.widget(pos, space, { side: -1, key: "sb" }));
        return !node.isLeaf;
      });
      return DecorationSet.create(state.doc, decos);
    },
  },
});

export function setWhitespace(view: EditorView, value: Whitespace): void {
  const now = key.getState(view.state);
  if (now?.indentFirstLine !== value.indentFirstLine || now?.ignoreLineBreak !== value.ignoreLineBreak) {
    view.dispatch(view.state.tr.setMeta(key, value).setMeta("addToHistory", false));
  }
}
