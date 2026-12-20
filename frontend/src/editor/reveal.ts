// Typora 1 inline syntax reveal: markdown delimiters around the caret appear in place
// (`**bold**`, `*italic*`, `` `code` ``, `[text](url)`, etc.) and hide when the caret leaves.
//
// Adapted from Marpora (`web/src/editor/reveal.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import type { Mark, Node as PMNode } from "prosemirror-model";
import { type EditorState, Plugin, PluginKey } from "prosemirror-state";
import { Decoration, DecorationSet } from "prosemirror-view";

export function delimiters(mark: Mark): [string, string] | null {
  const a = mark.attrs;
  switch (mark.type.name) {
    case "strong":
    case "em":
      return [String(a.markup), String(a.markup)];
    case "code":
      return ["`", "`"];
    case "strike":
      return ["~~", "~~"];
    case "highlight":
      return ["==", "=="];
    case "sup":
      return ["^", "^"];
    case "sub":
      return ["~", "~"];
    case "link":
      if (a.kind === "bare") return null;
      if (a.kind === "angle") return ["<", ">"];
      return ["[", `](${a.href}${a.title ? ` "${a.title}"` : ""})`];
    default:
      return null;
  }
}

function markRun(parent: PMNode, index: number, mark: Mark): [number, number] {
  let start = index;
  while (start > 0 && mark.isInSet(parent.child(start - 1).marks)) start--;
  let end = index;
  while (end < parent.childCount - 1 && mark.isInSet(parent.child(end + 1).marks)) end++;
  let from = 0;
  for (let i = 0; i < start; i++) from += parent.child(i).nodeSize;
  let to = from;
  for (let i = start; i <= end; i++) to += parent.child(i).nodeSize;
  return [from, to];
}

function meta(text: string, side: "before" | "after"): HTMLElement {
  const span = document.createElement("span");
  span.className = `md-meta md-${side}`;
  span.contentEditable = "false";
  span.textContent = text;
  return span;
}

export function revealDecorations(state: EditorState): DecorationSet {
  const { $head } = state.selection;
  const parent = $head.parent;
  if (!parent.inlineContent || parent.type.spec.code) return DecorationSet.empty;

  const decos: Decoration[] = [];
  const seen = new Set<string>();
  const base = $head.start();
  const candidates: [PMNode | null, number][] = [
    [$head.nodeBefore, $head.index() - 1],
    [$head.nodeAfter, $head.index()],
  ];
  for (const [node, index] of candidates) {
    if (!node || index < 0) continue;
    for (const mark of node.marks) {
      const delims = delimiters(mark);
      if (!delims) continue;
      const [from, to] = markRun(parent, index, mark);
      const key = `${mark.type.name}:${base + from}`;
      const dedupKey = `${key}:${delims[0]}:${delims[1]}`;
      if (seen.has(dedupKey)) continue;
      seen.add(dedupKey);
      decos.push(
        Decoration.widget(base + from, () => meta(delims[0], "before"), {
          side: -1,
          marks: [],
          ignoreSelection: true,
          key: `${key}:b:${delims[0]}`,
        }),
        Decoration.widget(base + to, () => meta(delims[1], "after"), {
          side: 1,
          marks: [],
          ignoreSelection: true,
          key: `${key}:a:${delims[1]}`,
        }),
        Decoration.inline(base + from, base + to, { class: "md-expand" }),
      );
    }
  }
  return DecorationSet.create(state.doc, decos);
}

export const revealPlugin = new Plugin({
  key: new PluginKey("jotter-reveal"),
  props: {
    decorations: revealDecorations,
  },
});
