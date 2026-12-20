// Keeps the Rust `Document` in step with ProseMirror at top-level block granularity.
// ProseMirror shares unchanged child PMNode references across transactions, so identity
// comparison finds the minimal changed block range without re-serializing untouched blocks.
//
// Adapted from Marpora (`web/src/editor/sync.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { Fragment, Node as PMNode } from "prosemirror-model";
import { Plugin, PluginKey, type Transaction } from "prosemirror-state";
import { Decoration, DecorationSet, type EditorView } from "prosemirror-view";
import type { Backend, Patch, RemotePatch } from "../ipc";
import { parseMarkdown, type PMNodeJson, serializeBlocks as wasmSerializeBlocks } from "../md";
import { schema } from "./schema";

/** Transaction meta marking updates originating from Rust / disk / source mode. */
export const remoteMeta = "jotter-remote";

/** Transaction meta highlighting remotely replaced block ranges briefly. */
export const remoteHighlightKey = new PluginKey<DecorationSet>("jotter-remote-highlight");

const HIGHLIGHT_MS = 1600;

export function remoteHighlightPlugin(): Plugin<DecorationSet> {
  return new Plugin<DecorationSet>({
    key: remoteHighlightKey,
    state: {
      init: () => DecorationSet.empty,
      apply(tr, set) {
        set = set.map(tr.mapping, tr.doc);
        const range = tr.getMeta(remoteHighlightKey) as { from: number; to: number } | "clear" | undefined;
        if (range === "clear") return DecorationSet.empty;
        if (!range) return set;
        const decos: Decoration[] = [];
        tr.doc.nodesBetween(range.from, Math.min(range.to, tr.doc.content.size), (node, pos) => {
          decos.push(Decoration.node(pos, pos + node.nodeSize, { class: "md-remote-edit" }));
          return false;
        });
        return set.add(tr.doc, decos);
      },
    },
    props: { decorations: (state) => remoteHighlightKey.getState(state) },
    view: () => {
      let timer: ReturnType<typeof setTimeout> | undefined;
      return {
        update(view, prev) {
          const set = remoteHighlightKey.getState(view.state);
          if (set === remoteHighlightKey.getState(prev) || set === DecorationSet.empty) return;
          clearTimeout(timer);
          timer = setTimeout(() => {
            if (!view.isDestroyed) {
              view.dispatch(view.state.tr.setMeta(remoteHighlightKey, "clear").setMeta("addToHistory", false));
            }
          }, HIGHLIGHT_MS);
        },
        destroy: () => clearTimeout(timer),
      };
    },
  });
}

export interface BlockRange {
  start: number;
  delete: number;
  insert: PMNode[];
}

/** Smallest contiguous range of top-level blocks that transforms `a` into `b`. */
export function diffBlocks(a: PMNode, b: PMNode): BlockRange | null {
  const ac = a.childCount;
  const bc = b.childCount;
  let prefix = 0;
  while (prefix < ac && prefix < bc && a.child(prefix) === b.child(prefix)) prefix++;
  if (prefix === ac && prefix === bc) return null;
  let suffix = 0;
  const max = Math.min(ac, bc) - prefix;
  while (suffix < max && a.child(ac - 1 - suffix) === b.child(bc - 1 - suffix)) suffix++;
  const insert: PMNode[] = [];
  for (let i = prefix; i < bc - suffix; i++) insert.push(b.child(i));
  return { start: prefix, delete: ac - prefix - suffix, insert };
}

function blockPos(doc: PMNode, index: number): number {
  let pos = 0;
  for (let i = 0; i < index; i++) pos += doc.child(i).nodeSize;
  return pos;
}

function replaceBlocks(doc: PMNode, r: BlockRange): PMNode {
  const children: PMNode[] = [];
  doc.forEach((n) => children.push(n));
  children.splice(r.start, r.delete, ...r.insert);
  return doc.copy(Fragment.from(children));
}

export interface DocSyncOptions {
  /** Debounce delay in ms before flushing patches to the backend. */
  delay?: number;
  /** Optional serializer override for unit tests without loaded WASM. */
  serializeBlocks?: (nodes: readonly PMNodeJson[]) => string[];
  /** Called whenever the backend reports an updated dirty status. */
  onDirtyChange?: (dirty: boolean) => void;
}

export class DocSync {
  private synced: PMNode;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private inflight: Promise<void> | null = null;
  private view: EditorView | null = null;
  private readDoc: (() => PMNode) | null = null;
  private delay: number;
  private serialize: (nodes: readonly PMNodeJson[]) => string[];
  private onDirtyChange?: (dirty: boolean) => void;

  constructor(
    private backend: Backend,
    doc: PMNode,
    private version: number,
    opts: DocSyncOptions = {},
  ) {
    this.synced = doc;
    this.delay = opts.delay ?? 40;
    this.serialize = opts.serializeBlocks ?? wasmSerializeBlocks;
    this.onDirtyChange = opts.onDirtyChange;
  }

  /** Attach an explicit document getter (used by unit tests without an `EditorView`). */
  attachDoc(getDoc: () => PMNode): void {
    this.readDoc = getDoc;
  }

  plugin(): Plugin {
    return new Plugin({
      key: new PluginKey("jotter-sync"),
      view: (view) => {
        this.view = view;
        return {
          update: (v, prev) => {
            if (v.state.doc !== prev.doc) this.schedule();
          },
          destroy: () => {
            if (this.timer) clearTimeout(this.timer);
            this.timer = null;
            this.view = null;
          },
        };
      },
    });
  }

  get currentVersion(): number {
    return this.version;
  }

  /** Update the baseline snapshot after a full document load (e.g. open or source exit). */
  reset(doc: PMNode, version: number): void {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    this.synced = doc;
    this.version = version;
  }

  /** Send all pending blockwise edits to Rust immediately before returning. */
  async flush(): Promise<void> {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    while (true) {
      while (this.inflight) await this.inflight;
      const doc = this.view ? this.view.state.doc : this.readDoc?.() ?? null;
      if (!doc) return;
      const range = diffBlocks(this.synced, doc);
      if (!range) return;
      const jsonNodes = range.insert.map((node) => node.toJSON() as PMNodeJson);
      const patch: Patch = {
        baseVersion: this.version,
        start: range.start,
        delete: range.delete,
        insert: this.serialize(jsonNodes),
      };
      let failed = false;
      this.inflight = this.backend
        .applyPatch(patch)
        .then((res) => {
          this.version = res.version;
          this.synced = doc;
          this.onDirtyChange?.(res.dirty);
        })
        .catch(async () => {
          failed = true;
          await this.resync();
        });
      try {
        await this.inflight;
      } finally {
        this.inflight = null;
      }
      if (failed) return;
    }
  }

  private schedule(): void {
    if (this.timer) clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.flush(), this.delay);
  }

  /** Apply an external patch; resyncs on version mismatch or overlapping unsent edits. */
  async applyRemote(patch: RemotePatch): Promise<void> {
    const view = this.view;
    if (!view) return;
    while (this.inflight) await this.inflight;
    if (patch.version !== this.version + 1) return this.resync();

    const insert = patch.insert.map((json) => PMNode.fromJSON(schema, json as PMNodeJson));
    const remote: BlockRange = { start: patch.start, delete: patch.delete, insert };
    const local = diffBlocks(this.synced, view.state.doc);

    let start = remote.start;
    if (local) {
      const localEnd = local.start + local.delete;
      const remoteEnd = remote.start + remote.delete;
      const disjoint = remoteEnd < local.start || remote.start > localEnd;
      if (!disjoint) return this.resync();
      if (remote.start > localEnd) start += local.insert.length - local.delete;
    }

    const doc = view.state.doc;
    const from = blockPos(doc, start);
    const to = blockPos(doc, start + remote.delete);
    const content = insert.length || doc.childCount > remote.delete ? insert : [schema.nodes.paragraph.create()];
    const size = content.reduce((n, node) => n + node.nodeSize, 0);
    const tr = view.state.tr
      .replaceWith(from, to, content)
      .setMeta(remoteMeta, true)
      .setMeta(remoteHighlightKey, { from, to: from + size });
    this.synced = replaceBlocks(this.synced, { ...remote, insert: content });
    this.version = patch.version;
    view.dispatch(tr);
  }

  /** Reload the full canonical document from the backend. */
  async resync(): Promise<void> {
    const view = this.view;
    if (!view) return;
    const snapshot = await this.backend.initialDocument();
    const parsed = parseMarkdown(snapshot.source);
    const doc = PMNode.fromJSON(schema, parsed.doc);
    const tr: Transaction = view.state.tr
      .replaceWith(0, view.state.doc.content.size, doc.content)
      .setMeta(remoteMeta, true)
      .setMeta("addToHistory", false);
    this.synced = tr.doc;
    this.version = snapshot.version;
    this.onDirtyChange?.(snapshot.dirty);
    view.dispatch(tr);
  }
}
