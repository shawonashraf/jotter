// Source Code Mode (Ctrl+/): raw Markdown in a CodeMirror 5 editor sharing canonical
// bytes with the Rust `Document` (or `MemoryBackend` in dev/tests).
//
// Adapted from Marpora (`web/src/chrome/source.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { TextSelection } from "prosemirror-state";
import type { EditorView } from "prosemirror-view";
import { type CodeMirrorEditor, codemirror, loadAddon, loadMode } from "../cm";
import type { DocSync } from "../editor/sync";
import type { Backend } from "../ipc";
import { parseMarkdown } from "../md";

const utf8 = new TextEncoder();

const SOURCE_EDITS = new Set([
  "undo",
  "redo",
  "delete-line",
  "delete-word",
  "move-row-up",
  "move-row-down",
  "upper-case",
  "lower-case",
]);

function blockStarts(text: string): number[] {
  if (!text) return [0];
  return parseMarkdown(text).blocks.map(([start]) => start);
}

function lineOfByte(text: string, byte: number): number {
  const bytes = utf8.encode(text);
  let line = 0;
  for (let i = 0; i < byte && i < bytes.length; i++) if (bytes[i] === 10) line++;
  return line;
}

function byteOfLine(text: string, line: number): number {
  let index = 0;
  for (let l = 0; l < line; l++) {
    const nl = text.indexOf("\n", index);
    if (nl < 0) break;
    index = nl + 1;
  }
  return utf8.encode(text.slice(0, index)).length;
}

export function blockOfLine(text: string, line: number): number {
  const byte = byteOfLine(text, line);
  const starts = blockStarts(text);
  let block = 0;
  while (block + 1 < starts.length && starts[block + 1] <= byte) block++;
  return block;
}

export interface SourceOpts {
  backend: Backend;
  getSync(): DocSync | null;
  getView(): EditorView | null;
  loadDoc(source: string, version: number): void;
  onChange?(text: string): void;
  onDirtyChange?(dirty: boolean): void;
}

export interface SourceHandle {
  readonly active: boolean;
  readonly codeMirror: CodeMirrorEditor | null;
  enter(): Promise<void>;
  exit(): Promise<void>;
  toggle(): Promise<boolean>;
  flush(): Promise<void>;
  reload(): Promise<void>;
  setReadOnly(on: boolean): void;
  execCommand(id: string): void;
  destroy(): void;
}

export function createSourceEditor(mount: HTMLElement, opts: SourceOpts): SourceHandle {
  let editor: CodeMirrorEditor | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let sent = "";
  let active = false;
  let readOnly = false;
  let gen = 0;

  const flush = async (): Promise<void> => {
    if (timer) clearTimeout(timer);
    timer = null;
    if (!active || !editor) return;
    const text = editor.getValue();
    if (text === sent) return;
    sent = text;
    await opts.backend.replaceSource(text);
    opts.onDirtyChange?.(true);
  };

  const ensureEditor = async (text: string): Promise<CodeMirrorEditor> => {
    if (editor) return editor;
    const cm = await codemirror();
    await Promise.all([
      loadMode({ name: "Markdown", mode: "markdown" }),
      loadAddon("selection/active-line"),
    ]);
    editor = cm(mount, {
      value: text,
      mode: { name: "markdown", highlightFormatting: true, xml: false },
      theme: "typora-default",
      lineWrapping: true,
      styleActiveLine: true,
      indentUnit: 4,
      lineSeparator: text.includes("\r\n") ? "\r\n" : null,
      extraKeys: { Tab: "indentMore", "Shift-Tab": "indentLess" },
    });
    editor.on("changes", () => {
      if (!active || !editor) return;
      opts.onChange?.(editor.getValue());
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => void flush(), 300);
    });
    return editor;
  };

  const enter = async (): Promise<void> => {
    if (active) return;
    const myGen = ++gen;
    const view = opts.getView();
    const block = view ? view.state.doc.resolve(view.state.selection.head).index(0) : 0;
    await opts.getSync()?.flush();
    if (myGen !== gen) return;
    const snapshot = await opts.backend.initialDocument();
    if (myGen !== gen) return;
    const cm = await ensureEditor(snapshot.source);
    if (myGen !== gen) return;
    cm.setOption("lineSeparator", snapshot.source.includes("\r\n") ? "\r\n" : null);
    cm.setOption("readOnly", readOnly);
    sent = snapshot.source;
    cm.setValue(snapshot.source);
    cm.clearHistory();
    active = true;
    document.body.classList.add("typora-sourceview-on");
    cm.refresh();
    const start = blockStarts(snapshot.source)[block] ?? 0;
    const line = lineOfByte(snapshot.source, start);
    cm.setCursor(line, 0);
    cm.scrollIntoView({ line, ch: 0 }, 100);
    cm.focus();
  };

  const exit = async (): Promise<void> => {
    const myGen = ++gen;
    if (!active || !editor) return;
    await flush();
    if (myGen !== gen) return;
    const text = editor.getValue();
    const block = blockOfLine(text, editor.getCursor().line);
    active = false;
    document.body.classList.remove("typora-sourceview-on");
    const snapshot = await opts.backend.initialDocument();
    if (myGen !== gen) return;
    opts.loadDoc(snapshot.source, snapshot.version);
    const view = opts.getView();
    if (view) {
      let pos = 0;
      for (let i = 0; i < block && i < view.state.doc.childCount; i++) {
        pos += view.state.doc.child(i).nodeSize;
      }
      const sel = TextSelection.near(view.state.doc.resolve(Math.min(pos + 1, view.state.doc.content.size)));
      view.dispatch(view.state.tr.setSelection(sel).scrollIntoView());
      view.focus();
    }
  };

  const reload = async (): Promise<void> => {
    if (!active || !editor) return;
    const snapshot = await opts.backend.initialDocument();
    if (snapshot.source === editor.getValue()) return;
    const cursor = editor.getCursor();
    sent = snapshot.source;
    editor.setValue(snapshot.source);
    editor.setCursor(cursor.line, cursor.ch);
  };

  const execCommand = (id: string): void => {
    if (!editor) return;
    if (readOnly && SOURCE_EDITS.has(id)) return;
    const cursor = editor.getCursor();
    const line = (n: number) => editor!.getLine(n);
    const swap = (other: number) => {
      if (!editor || other < 0 || other >= editor.lineCount()) return;
      const [a, b] = [Math.min(cursor.line, other), Math.max(cursor.line, other)];
      editor.replaceRange(`${line(b)}\n${line(a)}`, { line: a, ch: 0 }, { line: b, ch: line(b).length });
      editor.setCursor(other, cursor.ch);
    };
    const recase = (change: (t: string) => string) =>
      editor!.replaceSelection(change(editor!.getSelection()), "around");
    const actions: Record<string, () => void> = {
      undo: () => editor!.undo(),
      redo: () => editor!.redo(),
      "jump-top": () => editor!.execCommand("goDocStart"),
      "jump-bottom": () => editor!.execCommand("goDocEnd"),
      "jump-selection": () => editor!.scrollIntoView(null),
      "select-word": () => {
        const word = editor!.findWordAt(cursor);
        editor!.setSelection(word.anchor, word.head);
      },
      "select-line": () =>
        editor!.setSelection(
          { line: cursor.line, ch: 0 },
          { line: cursor.line, ch: line(cursor.line).length },
        ),
      "delete-line": () => editor!.execCommand("deleteLine"),
      "delete-word": () => {
        const word = editor!.findWordAt(cursor);
        editor!.replaceRange("", word.anchor, word.head);
      },
      "move-row-up": () => swap(cursor.line - 1),
      "move-row-down": () => swap(cursor.line + 1),
      "upper-case": () => recase((t) => t.toUpperCase()),
      "lower-case": () => recase((t) => t.toLowerCase()),
    };
    actions[id]?.();
    editor.focus();
  };

  return {
    get active() {
      return active;
    },
    get codeMirror() {
      return editor;
    },
    enter,
    exit,
    async toggle() {
      if (active) await exit();
      else await enter();
      return active;
    },
    flush,
    reload,
    setReadOnly(on: boolean) {
      readOnly = on;
      editor?.setOption("readOnly", on);
    },
    execCommand,
    destroy() {
      gen += 1;
      if (timer) clearTimeout(timer);
      timer = null;
      editor = null;
      active = false;
    },
  };
}
