// Typora 1 active block markers (`md-focus` and `md-focus-container`) used by Focus Mode (F8).
//
// Adapted from Marpora (`web/src/editor/focus.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { type EditorState, Plugin, PluginKey } from "prosemirror-state";
import { Decoration, DecorationSet } from "prosemirror-view";

export function isFocused(decorations: readonly Decoration[]): boolean {
  return decorations.some((d) => Boolean(d.spec.focus));
}

function build(state: EditorState): DecorationSet {
  const { $head } = state.selection;
  const decos: Decoration[] = [];
  for (let d = 1; d <= $head.depth; d++) {
    const from = $head.before(d);
    const node = $head.node(d);
    const cls = d === $head.depth ? "md-focus" : "md-focus-container";
    decos.push(Decoration.node(from, from + node.nodeSize, { class: cls }, { focus: d === $head.depth }));
  }
  return DecorationSet.create(state.doc, decos);
}

export const focusPlugin = new Plugin({
  key: new PluginKey("jotter-focus"),
  props: {
    decorations: build,
  },
});
