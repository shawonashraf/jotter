// Markdown ⇄ ProseMirror JSON bridge via the `jotter-md` WASM module.
// Matches `crates/md/src/wasm.rs` exports:
//   - parse(src, flavorJson) -> string ({ doc, blocks })
//   - serializeBlocks(blocksJson) -> string[]
//   - serializeDoc(docJson) -> string
//
// Adapted from Marpora (`web/src/md.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import init, {
  parse as wasmParse,
  serializeBlocks as wasmSerializeBlocks,
  serializeDoc as wasmSerializeDoc,
} from "./md/pkg/jotter_md.js";
import wasmUrl from "./md/pkg/jotter_md_bg.wasm?url";

/** Optional syntax flags matching `crates/md/src/options.rs::Flavor` (camelCase). */
export interface Flavor {
  inlineMath: boolean;
  highlight: boolean;
  subscript: boolean;
  superscript: boolean;
}

export interface PMMarkJson {
  type: string;
  attrs?: Record<string, unknown>;
}

export interface PMNodeJson {
  type: string;
  attrs?: Record<string, unknown>;
  content?: PMNodeJson[];
  marks?: PMMarkJson[];
  text?: string;
}

export interface ParsedDocJson {
  doc: PMNodeJson;
  /** Byte ranges `[start, end]` of top-level blocks in the UTF-8 source. */
  blocks: [number, number][];
}

export const DEFAULT_FLAVOR: Flavor = {
  inlineMath: false,
  highlight: false,
  subscript: false,
  superscript: false,
};

let ready: Promise<void> | null = null;
let currentFlavor: Flavor = { ...DEFAULT_FLAVOR };

export function setFlavor(f: Partial<Flavor>): void {
  currentFlavor = { ...currentFlavor, ...f };
}

export function getFlavor(): Readonly<Flavor> {
  return currentFlavor;
}

export function initMd(): Promise<void> {
  ready ??= init({ module_or_path: wasmUrl }).then(() => undefined);
  return ready;
}

export function parseMarkdown(src: string, flavor: Flavor = currentFlavor): ParsedDocJson {
  const raw = wasmParse(src, JSON.stringify(flavor));
  return JSON.parse(raw) as ParsedDocJson;
}

export function serializeBlocks(nodes: readonly PMNodeJson[]): string[] {
  if (nodes.length === 0) return [];
  return wasmSerializeBlocks(JSON.stringify(nodes));
}

export function serializeDoc(doc: PMNodeJson): string {
  return wasmSerializeDoc(JSON.stringify(doc));
}
