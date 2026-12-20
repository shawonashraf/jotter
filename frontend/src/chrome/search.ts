// Controller for the find and replace panel (`SearchPanel.tsx`).
// Editor-specific ProseMirror & CodeMirror 5 targets are plugged in by Task 7 via `SearchTarget`.
//
// Adapted from Marpora (`web/src/chrome/search.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { setUi, ui } from "./store";

export const MAX_HITS = 5000;

export interface SearchOptions {
  caseSensitive: boolean;
  wholeWord: boolean;
  regexp: boolean;
}

export interface SearchStatus {
  count: number;
  current: number;
}

/** Typora's search expression; null when `text` is empty or not a valid regexp. */
export function buildPattern(text: string, o: SearchOptions): RegExp | null {
  if (!text) return null;
  const flags = o.caseSensitive ? "g" : "gi";
  if (o.regexp) {
    try {
      return new RegExp(o.wholeWord ? `\\b${text.replace(/^\\b|\\b$/g, "")}\\b` : text, flags);
    } catch {
      return null;
    }
  }
  const escaped = text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return new RegExp(o.wholeWord ? `\\b${escaped}\\b` : escaped, flags);
}

export interface SearchTarget {
  find(pattern: RegExp | null): SearchStatus;
  step(dir: 1 | -1): SearchStatus;
  replace(text: string, regexp: boolean): SearchStatus;
  replaceAll(text: string, regexp: boolean): number;
  status(): SearchStatus;
  selectedText(): string;
  focus(): void;
  undo(): void;
}

/** Find/replace controller shared across WYSIWYG and Source Mode. */
export class Search {
  private target: SearchTarget | null = null;
  private messageTimer: ReturnType<typeof setTimeout> | null = null;
  options: SearchOptions = { caseSensitive: false, wholeWord: false, regexp: false };
  query = "";
  replacement = "";

  constructor(private makeTarget: () => SearchTarget) {}

  open(replace: boolean): void {
    this.target = this.makeTarget();
    const selected = this.target.selectedText();
    if (selected && !selected.includes("\n")) this.query = selected;
    setUi("search", { open: true, replace, message: null, focus: ui.search.focus + 1 });
    this.run();
  }

  setMode(replace: boolean): void {
    setUi("search", { replace, message: null, focus: ui.search.focus + 1 });
  }

  close(): void {
    if (!ui.search.open) return;
    this.target?.find(null);
    this.target?.focus();
    this.target = null;
    setUi("search", { open: false, replace: false, message: null, status: "", error: false });
  }

  setQuery(text: string): void {
    this.query = text;
    this.run();
  }

  setOption(name: keyof SearchOptions, on: boolean): void {
    this.options = { ...this.options, [name]: on };
    setUi("search", "options", { ...this.options });
    this.run();
  }

  step(dir: 1 | -1): void {
    if (!ui.search.open || !this.target) {
      if (!this.query) return this.open(false);
      this.open(ui.search.replace);
    }
    this.show(this.target!.step(dir));
  }

  replace(): void {
    if (this.target) this.show(this.target.replace(this.replacement, this.options.regexp));
  }

  replaceAll(): void {
    if (!this.target) return;
    const n = this.target.replaceAll(this.replacement, this.options.regexp);
    if (!n) return;
    this.show(this.target.status());
    this.message(`Replaced ${n} occurrence(s)`);
  }

  undo(): void {
    this.target?.undo();
    setUi("search", "message", null);
    this.run();
  }

  dismissMessage(): void {
    setUi("search", "message", null);
  }

  refresh(): void {
    if (ui.search.open && this.target) this.show(this.target.status());
  }

  retarget(): void {
    if (!ui.search.open) return;
    this.target = this.makeTarget();
    this.run();
  }

  private run(): void {
    if (!this.target) return;
    const pattern = buildPattern(this.query, this.options);
    this.show(this.target.find(pattern));
  }

  private show({ count, current }: SearchStatus): void {
    if (!this.query) setUi("search", { status: "", error: false });
    else if (count >= MAX_HITS) setUi("search", { status: "5000+", error: true });
    else if (count) setUi("search", { status: `${current + 1} / ${count}`, error: false });
    else setUi("search", { status: "No Results", error: true });
  }

  private message(text: string): void {
    if (this.messageTimer) clearTimeout(this.messageTimer);
    setUi("search", "message", text);
    this.messageTimer = setTimeout(() => setUi("search", "message", null), 5000);
  }
}
