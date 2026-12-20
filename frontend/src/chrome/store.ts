// UI state shared by the Typora 1 chrome (sidebar, footer, overlays) and editor.
//
// Adapted from Marpora (`web/src/chrome/store.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import type { Node as PMNode } from "prosemirror-model";
import { createStore } from "solid-js/store";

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

export function outlineOf(doc: PMNode): OutlineItem[] {
  const out: OutlineItem[] = [];
  doc.forEach((node, pos) => {
    if (node.type.name === "heading") {
      out.push({ level: node.attrs.level, text: node.textContent, pos });
    }
  });
  return out;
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

export function countDoc(doc: PMNode, selection = ""): Counts {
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
  const breaks = Math.max(0, parts - 1);
  return {
    words,
    chars,
    lines: length + breaks ? newlines + breaks + 1 : 0,
    selWords: countWords(selection),
    selChars: selection.length,
  };
}
