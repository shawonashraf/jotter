// Keyboard navigation into blocks whose raw source is hidden until focused
// (math blocks, HTML blocks, diagram fences), plus grapheme-safe Left/Right stepping.
//
// Adapted from Marpora (`web/src/editor/navigation.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { keymap } from "prosemirror-keymap";
import type { Node as PMNode } from "prosemirror-model";
import { type Command, Selection, TextSelection } from "prosemirror-state";
import { isDiagramLang } from "./fence";
import { langOf } from "./schema";

function hidesSource(node: PMNode): boolean {
  if (node.type.name === "math_block" || node.type.name === "html_block") return true;
  return node.type.name === "code_block" && isDiagramLang(langOf(node));
}

function enter(dir: 1 | -1, unit: "up" | "down" | "left" | "right"): Command {
  return (state, dispatch, view) => {
    const { $head, empty } = state.selection;
    if (!empty || !view || $head.depth < 1 || !view.endOfTextblock(unit)) return false;
    const from = dir > 0 ? $head.after() : $head.before();
    const next = Selection.findFrom(state.doc.resolve(from), dir, true);
    if (!next || !hidesSource(next.$head.parent)) return false;
    if (dispatch) {
      const $m = next.$head;
      const pos = dir > 0 ? $m.start() : $m.end();
      dispatch(state.tr.setSelection(TextSelection.create(state.doc, pos)).scrollIntoView());
    }
    return true;
  };
}

export const hiddenSourceKeys = keymap({
  ArrowDown: enter(1, "down"),
  ArrowRight: enter(1, "right"),
  ArrowUp: enter(-1, "up"),
  ArrowLeft: enter(-1, "left"),
});
