// Incremental blockwise decoration rebuilding: keeps unchanged top-level block
// decorations across transactions and rebuilds only blocks touched by a change.
//
// Adapted from Marpora (`web/src/editor/blockwise.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import type { Node as PMNode } from "prosemirror-model";
import type { Transaction } from "prosemirror-state";
import { type Decoration, DecorationSet } from "prosemirror-view";

export type Build = (doc: PMNode, from: number, to: number) => Decoration[];

function blocksAround(doc: PMNode, from: number, to: number): [number, number] {
  const clamp = (pos: number) => doc.resolve(Math.min(Math.max(pos, 0), doc.content.size));
  const $from = clamp(from);
  const $to = clamp(to);
  return [$from.depth ? $from.before(1) : $from.pos, $to.depth ? $to.after(1) : $to.pos];
}

/** Changed ranges of `tr.doc` mapped through subsequent steps, plus optional extra positions. */
export function changedRanges(tr: Transaction, also: number[] = []): [number, number][] {
  const ranges: [number, number][] = [];
  tr.mapping.maps.forEach((map, i) => {
    const after = tr.mapping.slice(i + 1);
    map.forEach((_from, _to, start, end) => ranges.push([after.map(start, -1), after.map(end, 1)]));
  });
  for (const pos of also) ranges.push([pos, pos]);
  return ranges;
}

export function buildAll(doc: PMNode, build: Build): DecorationSet {
  return DecorationSet.create(doc, build(doc, 0, doc.content.size));
}

export function rebuild(
  set: DecorationSet,
  tr: Transaction,
  ranges: [number, number][],
  build: Build,
): DecorationSet {
  let next = set.map(tr.mapping, tr.doc);
  for (const [from, to] of ranges) {
    const [start, end] = blocksAround(tr.doc, from, to);
    const stale = next.find(start, end).filter((d) => d.from >= start && d.to <= end);
    next = next.remove(stale).add(tr.doc, build(tr.doc, start, end));
  }
  return next;
}
