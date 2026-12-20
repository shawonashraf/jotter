// UI state shared by the Typora 1 chrome (sidebar, footer, overlays) and editor.
//
// Adapted from Marpora (`web/src/chrome/store.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import type { Node as PMNode } from "prosemirror-model";
import { createStore } from "solid-js/store";
import { diffBlocks } from "../editor/sync";

interface SidebarState {
  sidebar: boolean;
  sidebarTab: "outline" | "files";
}

const SIDEBAR_KEY = "jotter.sidebar";
export const DELIMITER_KEY = "jotter.wordCountDelimiter";

function savedDelimiter(): number {
  try {
    const d = Number(localStorage.getItem(DELIMITER_KEY));
    return d >= 0 && d <= 3 ? d : 0;
  } catch {
    return 0;
  }
}

function savedSidebar(): SidebarState {
  const defaults: SidebarState = { sidebar: false, sidebarTab: "outline" };
  try {
    const parsed = JSON.parse(sessionStorage.getItem(SIDEBAR_KEY) ?? "{}") as Partial<SidebarState>;
    const sidebarTab = parsed.sidebarTab === "files" ? "files" : "outline";
    return { sidebar: !!parsed.sidebar, sidebarTab };
  } catch {
    return defaults;
  }
}

export function saveSidebar(): void {
  try {
    const { sidebar, sidebarTab } = ui;
    sessionStorage.setItem(SIDEBAR_KEY, JSON.stringify({ sidebar, sidebarTab }));
  } catch {
    // Storage may be unavailable; defaults apply on next load.
  }
}

export interface OutlineItem {
  level: number;
  text: string;
  pos: number;
}

export interface Counts {
  words: number;
  chars: number;
  lines: number;
  selWords: number;
  selChars: number;
}

export const [ui, setUi] = createStore({
  ...savedSidebar(),
  outline: [] as OutlineItem[],
  activeHeading: -1,
  counts: { words: 0, chars: 0, lines: 0, selWords: 0, selChars: 0 } as Counts,
  wordCountPopover: false,
  wordDelimiter: savedDelimiter(),
  focusMode: false,
  typewriterMode: false,
  sourceMode: false,
  showStatusBar: true,
  theme: "jotter-light",
  path: null as string | null,
  dirty: false,
  quickOpen: false,
  tableDialog: false,
  closeDialog: false,
  docSeq: 0,
  libraryVersion: 0,
  outlineFilter: "",
  search: {
    open: false,
    replace: false,
    status: "",
    error: false,
    message: null as string | null,
    options: { caseSensitive: false, wholeWord: false, regexp: false },
    focus: 0,
  },
});

const outlineCache = new WeakMap<PMNode, OutlineItem[]>();

export function outlineOf(doc: PMNode): OutlineItem[] {
  let out = outlineCache.get(doc);
  if (!out) {
    out = [];
    doc.forEach((node, pos) => {
      if (node.type.name === "heading") {
        out!.push({ level: node.attrs.level, text: node.textContent, pos });
      }
    });
    outlineCache.set(doc, out);
  }
  return out;
}

/** True when two outlines have identical heading structure (ignoring shifted positions). */
export function outlineEqual(a: readonly OutlineItem[], b: readonly OutlineItem[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (a[i].level !== b[i].level || a[i].text !== b[i].text) return false;
  }
  return true;
}

/** Binary search for the last heading at or before `head` (`O(log H)`). */
export function activeHeadingIndex(outline: readonly OutlineItem[], head: number): number {
  let lo = 0;
  let hi = outline.length - 1;
  let idx = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >>> 1;
    if (outline[mid].pos <= head) {
      idx = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return idx;
}

// CJK characters count as one word each, matching Typora 1 behavior.
const CJK = /[぀-ヿ㐀-䶿一-鿿豈-﫿가-힯]/g;
const WORD = /[\p{L}\p{N}]+(?:['’][\p{L}\p{N}]+)*/gu;

export function countWords(text: string): number {
  const cjk = text.match(CJK)?.length ?? 0;
  return cjk + (text.replace(CJK, " ").match(WORD)?.length ?? 0);
}

export function countText(text: string, selection = ""): Counts {
  return {
    words: countWords(text),
    chars: text.replace(/\s/g, "").length,
    lines: text ? text.split("\n").length : 0,
    selWords: countWords(selection),
    selChars: selection.length,
  };
}

export function docText(doc: PMNode): string {
  return doc.textBetween(0, doc.content.size, "\n", " ");
}

interface BlockCounts {
  words: number;
  chars: number;
  newlines: number;
  length: number;
  text: boolean;
}

const blockCounts = new WeakMap<PMNode, BlockCounts>();

function countBlock(block: PMNode): BlockCounts {
  let c = blockCounts.get(block);
  if (!c) {
    const text = block.isLeaf ? " " : block.textBetween(0, block.content.size, "\n", " ");
    let holdsText = block.isTextblock || block.isLeaf;
    block.descendants((n) => {
      if (n.isBlock && (n.isTextblock || n.isLeaf)) holdsText = true;
      return !holdsText;
    });
    c = {
      words: countWords(text),
      chars: text.replace(/\s/g, "").length,
      newlines: text.split("\n").length - 1,
      length: text.length,
      text: holdsText,
    };
    blockCounts.set(block, c);
  }
  return c;
}

interface RawDocTotals {
  words: number;
  chars: number;
  newlines: number;
  length: number;
  parts: number;
}

const docTotalsCache = new WeakMap<PMNode, RawDocTotals>();
let lastCountedDoc: PMNode | null = null;
let lastCountedRaw: RawDocTotals | null = null;

function rawDocTotals(doc: PMNode): RawDocTotals {
  const cached = docTotalsCache.get(doc);
  if (cached) return cached;

  let raw: RawDocTotals;
  if (lastCountedDoc && lastCountedRaw) {
    const diff = diffBlocks(lastCountedDoc, doc);
    if (!diff) {
      raw = { ...lastCountedRaw };
    } else if (diff.delete + diff.insert.length < doc.childCount / 2) {
      raw = { ...lastCountedRaw };
      for (let i = diff.start; i < diff.start + diff.delete; i++) {
        const c = countBlock(lastCountedDoc.child(i));
        raw.words -= c.words;
        raw.chars -= c.chars;
        raw.newlines -= c.newlines;
        raw.length -= c.length;
        if (c.text) raw.parts--;
      }
      for (const block of diff.insert) {
        const c = countBlock(block);
        raw.words += c.words;
        raw.chars += c.chars;
        raw.newlines += c.newlines;
        raw.length += c.length;
        if (c.text) raw.parts++;
      }
    } else {
      raw = sumAllBlocks(doc);
    }
  } else {
    raw = sumAllBlocks(doc);
  }

  docTotalsCache.set(doc, raw);
  lastCountedDoc = doc;
  lastCountedRaw = raw;
  return raw;
}

function sumAllBlocks(doc: PMNode): RawDocTotals {
  let words = 0;
  let chars = 0;
  let newlines = 0;
  let length = 0;
  let parts = 0;
  doc.forEach((block) => {
    const c = countBlock(block);
    words += c.words;
    chars += c.chars;
    newlines += c.newlines;
    length += c.length;
    if (c.text) parts++;
  });
  return { words, chars, newlines, length, parts };
}

export function countDoc(doc: PMNode, selection = ""): Counts {
  const raw = rawDocTotals(doc);
  const breaks = Math.max(0, raw.parts - 1);
  return {
    words: raw.words,
    chars: raw.chars,
    lines: raw.length + breaks ? raw.newlines + breaks + 1 : 0,
    selWords: selection ? countWords(selection) : 0,
    selChars: selection.length,
  };
}
