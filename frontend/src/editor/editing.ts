// Edit menu selection, navigation, block-move, case-transform, and copy-as commands.
//
// Adapted from Marpora (`web/src/editor/editing.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { DOMSerializer, type Node as PMNode, type ResolvedPos } from "prosemirror-model";
import { type Command, type EditorState, NodeSelection, Selection, TextSelection } from "prosemirror-state";
import { sliceMarkdown } from "./clipboard";
import { schema } from "./schema";
import { moveRow, tableAt } from "./table";

type Range = { from: number; to: number };

let clipboardWriter = (text: string, html?: string): Promise<void> =>
  html
    ? navigator.clipboard.write([
        new ClipboardItem({
          "text/plain": new Blob([text], { type: "text/plain" }),
          "text/html": new Blob([html], { type: "text/html" }),
        }),
      ])
    : navigator.clipboard.writeText(text);

export function setClipboardWriter(write: (text: string, html?: string) => Promise<void>): void {
  clipboardWriter = write;
}

export function writeClipboard(text: string, html?: string): void {
  void clipboardWriter(text, html).catch((e) => console.error("[jotter]", e));
}

function blockText($pos: ResolvedPos): string {
  const block = $pos.parent;
  return block.textBetween(0, block.content.size, undefined, (leaf) =>
    leaf.type.name.endsWith("_break") ? "\n" : "\uFFFC",
  );
}

function wordRange(state: EditorState): Range | null {
  const { $from } = state.selection;
  if (!$from.parent.inlineContent) return null;
  const text = blockText($from);
  const at = $from.parentOffset;
  for (const seg of new Intl.Segmenter(undefined, { granularity: "word" }).segment(text)) {
    const end = seg.index + seg.segment.length;
    if (seg.isWordLike && seg.index <= at && at <= end) {
      return { from: $from.start() + seg.index, to: $from.start() + end };
    }
  }
  return null;
}

function lineRange(state: EditorState): Range | null {
  const { $from } = state.selection;
  if (!$from.parent.inlineContent) return null;
  const text = blockText($from);
  const at = $from.parentOffset;
  const start = text.lastIndexOf("\n", at - 1) + 1;
  const end = text.indexOf("\n", at);
  return { from: $from.start() + start, to: $from.start() + (end < 0 ? text.length : end) };
}

function scopeRange(state: EditorState): Range | null {
  const { $from } = state.selection;
  if (!$from.parent.inlineContent) return null;
  const marks = $from.marks();
  const block = { from: $from.start(), to: $from.end() };
  if (!marks.length) return block;
  const has = (node: PMNode) => marks.every((m) => m.isInSet(node.marks));
  const parent = $from.parent;
  let index = $from.index();
  if (index >= parent.childCount || !has(parent.child(index))) index--;
  if (index < 0 || !has(parent.child(index))) return block;
  let first = index;
  let last = index;
  while (first > 0 && has(parent.child(first - 1))) first--;
  while (last < parent.childCount - 1 && has(parent.child(last + 1))) last++;
  let from = $from.start();
  for (let i = 0; i < first; i++) from += parent.child(i).nodeSize;
  let to = from;
  for (let i = first; i <= last; i++) to += parent.child(i).nodeSize;
  return { from, to };
}

function selectRange(get: (state: EditorState) => Range | null): Command {
  return (state, dispatch) => {
    const range = get(state);
    if (!range) return false;
    if (dispatch) dispatch(state.tr.setSelection(TextSelection.create(state.doc, range.from, range.to)));
    return true;
  };
}

function deleteRange(get: (state: EditorState) => Range | null): Command {
  return (state, dispatch) => {
    const range = get(state);
    if (!range) return false;
    if (dispatch) dispatch(state.tr.delete(range.from, range.to).scrollIntoView());
    return true;
  };
}

const selectBlock: Command = (state, dispatch) => {
  const { $from, from, to } = state.selection;
  if ($from.parent.inlineContent && (from !== $from.start() || to !== $from.end())) {
    if (dispatch) dispatch(state.tr.setSelection(TextSelection.create(state.doc, $from.start(), $from.end())));
    return true;
  }
  const depth = $from.parent.inlineContent ? $from.depth - 1 : $from.depth;
  if (depth < 1) return false;
  if (dispatch) dispatch(state.tr.setSelection(NodeSelection.create(state.doc, $from.before(depth))));
  return true;
};

function rowDepth($from: ResolvedPos): number {
  let depth = $from.parent.inlineContent ? $from.depth : $from.depth + 1;
  if (depth > 1 && $from.node(depth - 1).type === schema.nodes.list_item && $from.index(depth - 1) === 0) {
    depth--;
  }
  return depth;
}

const deleteBlock: Command = (state, dispatch) => {
  const { $from } = state.selection;
  const depth = rowDepth($from);
  if (depth < 1 || depth > $from.depth) return false;
  if (dispatch) dispatch(state.tr.deleteRange($from.before(depth), $from.after(depth)).scrollIntoView());
  return true;
};

function moveBlock(up: boolean): Command {
  const row = moveRow(up);
  return (state, dispatch, view) => {
    const at = tableAt(state);
    if (at) return at.row > 0 ? row(state, dispatch, view) : false;
    const { $from, $to, anchor, head } = state.selection;
    const depth = rowDepth($from);
    if (depth < 1 || depth > $from.depth || $to.before(depth) !== $from.before(depth)) return false;
    const parent = $from.node(depth - 1);
    const index = $from.index(depth - 1);
    const other = up ? index - 1 : index + 1;
    if (other < 0 || other >= parent.childCount) return false;
    if (dispatch) {
      const node = $from.node(depth);
      const from = $from.before(depth);
      const shift = up ? -parent.child(other).nodeSize : parent.child(other).nodeSize;
      const tr = state.tr.delete(from, from + node.nodeSize).insert(from + shift, node);
      const map = (pos: number) => pos + shift;
      tr.setSelection(
        state.selection instanceof NodeSelection
          ? NodeSelection.create(tr.doc, map(state.selection.from))
          : TextSelection.create(tr.doc, map(anchor), map(head)),
      );
      dispatch(tr.scrollIntoView());
    }
    return true;
  };
}

function transform(change: (text: string) => string): Command {
  return (state, dispatch) => {
    const { from, to, empty } = state.selection;
    if (empty) return false;
    if (dispatch) {
      const tr = state.tr;
      state.doc.nodesBetween(from, to, (node, pos) => {
        if (!node.isText) return;
        const start = Math.max(from, pos);
        const end = Math.min(to, pos + node.nodeSize);
        const text = node.text!.slice(start - pos, end - pos);
        const changed = change(text);
        if (changed !== text) tr.replaceWith(start, end, schema.text(changed, node.marks));
      });
      dispatch(tr.setSelection(TextSelection.create(tr.doc, from, to)));
    }
    return true;
  };
}

const capitalize = (text: string) =>
  text.toLowerCase().replace(/(^|[^\p{L}\p{N}'’])(\p{L})/gu, (_, a: string, b: string) => a + b.toUpperCase());

function jump(to: (doc: PMNode) => Selection): Command {
  return (state, dispatch) => {
    if (dispatch) dispatch(state.tr.setSelection(to(state.doc)).scrollIntoView());
    return true;
  };
}

function selectionHtml(state: EditorState): string {
  const div = document.createElement("div");
  div.append(DOMSerializer.fromSchema(schema).serializeFragment(state.selection.content().content));
  return div.innerHTML;
}

function copy(make: (state: EditorState) => { text: string; html?: string }): Command {
  return (state, dispatch) => {
    if (state.selection.empty) return false;
    if (dispatch) {
      const { text, html } = make(state);
      writeClipboard(text, html);
    }
    return true;
  };
}

export const editingCommands: Record<string, Command> = {
  "select-block": selectBlock,
  "select-line": selectRange(lineRange),
  "select-scope": selectRange(scopeRange),
  "select-word": selectRange(wordRange),
  "jump-top": jump((doc) => Selection.atStart(doc)),
  "jump-bottom": jump((doc) => Selection.atEnd(doc)),
  "jump-selection": (state, dispatch) => {
    if (dispatch) dispatch(state.tr.scrollIntoView());
    return true;
  },
  "move-row-up": moveBlock(true),
  "move-row-down": moveBlock(false),
  "delete-block": deleteBlock,
  "delete-line": deleteRange(lineRange),
  "delete-scope": deleteRange(scopeRange),
  "delete-word": deleteRange(wordRange),
  "upper-case": transform((t) => t.toUpperCase()),
  "lower-case": transform((t) => t.toLowerCase()),
  capitalize: transform(capitalize),
  "copy-plain": copy((state) => ({
    text: state.doc.textBetween(state.selection.from, state.selection.to, "\n\n", ""),
  })),
  "copy-markdown": copy((state) => ({ text: sliceMarkdown(state.selection.content()) })),
  "copy-html": copy((state) => ({ text: selectionHtml(state) })),
  "copy-no-style": copy((state) => ({
    text: sliceMarkdown(state.selection.content()),
    html: selectionHtml(state),
  })),
};
