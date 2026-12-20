// Inspects right-click context inside ProseMirror (link, image, table, code/math/html
// block, and active styles) for context menus.
//
// Adapted from Marpora (`web/src/editor/contextmenu.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import type { ResolvedPos } from "prosemirror-model";
import { type EditorState, NodeSelection } from "prosemirror-state";
import type { EditorView } from "prosemirror-view";
import { imageNode } from "./imagetools";
import { linkAt } from "./links";
import { schema } from "./schema";

export interface MenuContext {
  editor: boolean;
  link?: boolean;
  image?: boolean;
  table?: boolean;
  block?: "code" | "math" | "html" | null;
  active?: string[];
}

const n = schema.nodes;
const MARKS: Record<string, string> = {
  strong: "strong",
  em: "em",
  code: "code",
  strike: "strike",
  highlight: "highlight",
  sup: "sup",
  sub: "sub",
  link: "link",
};

export function activeStyles(state: EditorState, $from: ResolvedPos = state.selection.$from): string[] {
  const marks =
    $from.pos === state.selection.from && state.storedMarks ? state.storedMarks : $from.marks();
  const active = marks.map((m) => MARKS[m.type.name]).filter(Boolean);
  const block = $from.parent;
  if (block.type === n.heading) active.push(`heading-${block.attrs.level}`);
  else if (block.type === n.paragraph) active.push("paragraph");
  for (let d = $from.depth - 1; d > 0; d--) {
    const node = $from.node(d);
    if (node.type === n.blockquote) active.push("quote");
    else if (node.type === n.ordered_list) active.push("ordered-list");
    else if (node.type === n.bullet_list) active.push("bullet-list");
    else if (node.type === n.list_item && node.attrs.checked !== null) active.push("task-list");
  }
  return [...new Set(active)];
}

function imagePos(view: EditorView, element: Element | null | undefined): number | null {
  const dom = element?.closest(".md-image, .md-html-inline");
  if (!dom || !view.dom.contains(dom)) return null;
  const pos = view.posAtDOM(dom, 0);
  for (const p of [pos, pos - 1]) {
    const node = p >= 0 ? view.state.doc.nodeAt(p) : null;
    if (node && imageNode(node, p)) return p;
  }
  return null;
}

export function menuContext(view: EditorView, target: EventTarget | null, x: number, y: number): MenuContext {
  if (!(target instanceof Node) || !view.dom.contains(target) || !view.editable) return { editor: false };
  const { state } = view;
  const at = view.posAtCoords({ left: x, top: y })?.pos ?? state.selection.from;
  const { from, to } = state.selection;
  const pos = at >= from && at <= to ? from : at;
  const $pos = state.doc.resolve(pos);
  let table = false;
  let block: MenuContext["block"] = null;
  for (let d = $pos.depth; d > 0; d--) {
    const type = $pos.node(d).type;
    if (type === n.table) table = true;
    else if (type === n.code_block) block = "code";
    else if (type === n.math_block) block = "math";
    else if (type === n.html_block) block = "html";
  }
  const element = target instanceof Element ? target : target.parentElement;
  if (element?.closest(".md-fences")) block = "code";
  else if (element?.closest(".md-math-block")) block = "math";
  else if (element?.closest(".md-htmlblock")) block = "html";
  const link = Boolean(element?.closest("a[href], .md-link")) || Boolean(linkAt(state, pos)?.attrs.href);
  const image = imagePos(view, element) !== null;
  return { editor: true, link, image, table, block, active: activeStyles(state, $pos) };
}

export function trackContextMenu(
  view: () => EditorView,
  enabled: () => boolean,
  send: (cx: MenuContext) => void,
): () => void {
  const report = (e: MouseEvent) => {
    if (!enabled()) return send({ editor: false });
    const v = view();
    const element = e.target instanceof Element ? e.target : null;
    const image = v.editable && v.dom.contains(element) ? imagePos(v, element) : null;
    if (image !== null && !(v.state.selection instanceof NodeSelection && v.state.selection.from === image)) {
      v.dispatch(v.state.tr.setSelection(NodeSelection.create(v.state.doc, image)));
    }
    send(menuContext(v, e.target, e.clientX, e.clientY));
  };
  const onDown = (e: MouseEvent) => {
    if (e.button === 2) report(e);
  };
  document.addEventListener("mousedown", onDown, true);
  document.addEventListener("contextmenu", report, true);
  return () => {
    document.removeEventListener("mousedown", onDown, true);
    document.removeEventListener("contextmenu", report, true);
  };
}
