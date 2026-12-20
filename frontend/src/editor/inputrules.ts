// Typora 1 as-you-type Markdown input rules for blocks, inline marks, tasks, images, and links.
//
// Adapted from Marpora (`web/src/editor/inputrules.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { InputRule, inputRules, textblockTypeInputRule, wrappingInputRule } from "prosemirror-inputrules";
import type { MarkType, Node as PMNode } from "prosemirror-model";
import type { EditorState } from "prosemirror-state";
import { type Flavor, getFlavor } from "../md";
import { schema } from "./schema";

const n = schema.nodes;
const m = schema.marks;

function markRule(
  regexp: RegExp,
  type: MarkType,
  attrs?: (match: RegExpMatchArray) => Record<string, unknown>,
  enabled?: () => boolean,
) {
  return new InputRule(regexp, (state, match, start, end) => {
    if (enabled && !enabled()) return null;
    const span = match[1];
    const content = match[match.length - 1];
    if (!span || !content || rangeHasCode(state, start, end)) return null;
    const delim = (span.length - content.length) / 2;
    const open = start + match[0].length - span.length;
    const textStart = open + delim;
    const textEnd = textStart + content.length;
    const tr = state.tr.delete(textEnd, end).delete(open, textStart);
    tr.addMark(open, open + content.length, type.create(attrs?.(match)));
    tr.removeStoredMark(type);
    return tr;
  });
}

function rangeHasCode(state: EditorState, from: number, to: number): boolean {
  let code = false;
  state.doc.nodesBetween(from, to, (node) => {
    if (m.code.isInSet(node.marks)) code = true;
  });
  return code;
}

function nodeRule(
  regexp: RegExp,
  make: (match: RegExpMatchArray) => PMNode,
  enabled?: () => boolean,
) {
  return new InputRule(regexp, (state, match, start, end) => {
    if (enabled && !enabled()) return null;
    if (rangeHasCode(state, start, end)) return null;
    const from = start + match[0].length - match[1].length;
    return state.tr.replaceWith(from, end, make(match));
  });
}

const flavorEnabled = (key: keyof Flavor) => () => getFlavor()[key];

const taskRule = new InputRule(/^\[( |x|X)\]\s$/, (state, match, start, end) => {
  const $start = state.doc.resolve(start);
  const depth = $start.depth - 1;
  if (depth < 1 || $start.node(depth).type !== n.list_item || $start.index(depth) !== 0) return null;
  return state.tr
    .delete(start, end)
    .setNodeMarkup($start.before(depth), null, { checked: match[1] !== " " });
});

export function markdownInputRules() {
  return inputRules({
    rules: [
      textblockTypeInputRule(/^(#{1,6})\s$/, n.heading, (match) => ({ level: match[1].length })),
      wrappingInputRule(/^\s*>\s$/, n.blockquote),
      wrappingInputRule(/^\s*([-+*])\s$/, n.bullet_list, (match) => ({ bullet: match[1] })),
      wrappingInputRule(
        /^(\d+)([.)])\s$/,
        n.ordered_list,
        (match) => ({ start: Number(match[1]), delim: match[2] }),
        (match, node) => node.childCount + Number(node.attrs.start) === Number(match[1]),
      ),
      taskRule,
      markRule(/(?:^|[^*\\])(\*\*([^*\s](?:[^*]*[^*\s])?)\*\*)$/, m.strong),
      markRule(/(?:^|[^_\w\\])(__([^_\s](?:[^_]*[^_\s])?)__)$/, m.strong, () => ({ markup: "__" })),
      markRule(/(?:^|[^*\\])(\*([^*\s](?:[^*]*[^*\s])?)\*)$/, m.em),
      markRule(/(?:^|[^_\w\\])(_([^_\s](?:[^_]*[^_\s])?)_)$/, m.em, () => ({ markup: "_" })),
      markRule(/(?:^|[^`\\])(`([^`]+)`)$/, m.code),
      markRule(/(?:^|[^~\\])(~~([^~\s](?:[^~]*[^~\s])?)~~)$/, m.strike),
      markRule(/(?:^|[^=\\])(==([^=\s](?:[^=]*[^=\s])?)==)$/, m.highlight, undefined, flavorEnabled("highlight")),
      markRule(/(?:^|[^^\\])(\^([^^\s](?:[^^]*[^^\s])?)\^)$/, m.sup, undefined, flavorEnabled("superscript")),
      markRule(/(?:^|[^~\\])(~([^~\s](?:[^~]*[^~\s])?)~)$/, m.sub, undefined, flavorEnabled("subscript")),
      nodeRule(
        /(?:^|[^$\\])(\$([^$\s](?:[^$]*[^$\s])?)\$)$/,
        (match) => n.math_inline.create({ tex: match[2] }),
        flavorEnabled("inlineMath"),
      ),
      nodeRule(/(!\[([^\]]*)\]\(([^)\s]+)(?:\s+"([^"]*)")?\))$/, (match) =>
        n.image.create({ alt: match[2], src: match[3], title: match[4] ?? "" }),
      ),
      nodeRule(/(?:^|[^!])(\[([^\]]+)\]\(([^)\s]*)(?:\s+"([^"]*)")?\))$/, (match) =>
        schema.text(match[2], [m.link.create({ href: match[3], title: match[4] ?? "" })]),
      ),
    ],
  });
}
