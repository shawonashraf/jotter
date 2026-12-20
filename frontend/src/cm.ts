// CodeMirror 5 loader for fenced code block syntax highlighting and Source Code Mode,
// matching Typora 1's `.cm-*` classes so themes style them unchanged.
//
// Adapted from Marpora (`web/src/cm.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

export interface ModeInfo {
  name: string;
  mime?: string;
  mode: string;
}

export interface CodeMirrorStatic {
  (host: HTMLElement, options: Record<string, unknown>): CodeMirrorEditor;
  runMode(text: string, mode: unknown, callback: (text: string, style: string | null) => void): void;
  findModeByName(name: string): ModeInfo | undefined;
  findModeByExtension(ext: string): ModeInfo | undefined;
  modes: Record<string, unknown>;
}

export interface CodeMirrorPos {
  line: number;
  ch: number;
}

export interface CodeMirrorEditor {
  getValue(): string;
  setValue(text: string): void;
  getCursor(): CodeMirrorPos;
  setCursor(line: number, ch?: number): void;
  scrollIntoView(pos: CodeMirrorPos | { from: CodeMirrorPos; to: CodeMirrorPos } | null, margin?: number): void;
  focus(): void;
  refresh(): void;
  on(event: string, handler: (...args: never[]) => void): void;
  off(event: string, handler: (...args: never[]) => void): void;
  getWrapperElement(): HTMLElement;
  clearHistory(): void;
  undo(): void;
  redo(): void;
  execCommand(name: string): void;
  posFromIndex(index: number): CodeMirrorPos;
  indexFromPos(pos: CodeMirrorPos): number;
  markText(from: CodeMirrorPos, to: CodeMirrorPos, options: { className: string }): { clear(): void };
  setSelection(anchor: CodeMirrorPos, head?: CodeMirrorPos, options?: { scroll?: boolean }): void;
  getSelection(): string;
  replaceRange(text: string, from: CodeMirrorPos, to?: CodeMirrorPos, origin?: string): void;
  operation<T>(fn: () => T): T;
  getLine(line: number): string;
  setOption(name: string, value: unknown): void;
  lineCount(): number;
  findWordAt(pos: CodeMirrorPos): { anchor: CodeMirrorPos; head: CodeMirrorPos };
  replaceSelection(text: string, select?: "around" | "start"): void;
}

const ROOT = "/node_modules/codemirror/";

const urls = import.meta.glob(
  [
    "/node_modules/codemirror/lib/codemirror.js",
    "/node_modules/codemirror/mode/meta.js",
    "/node_modules/codemirror/addon/runmode/runmode.js",
    "/node_modules/codemirror/addon/mode/*.js",
    "/node_modules/codemirror/addon/selection/active-line.js",
    "/node_modules/codemirror/mode/*/*.js",
  ],
  { query: "?url", import: "default", eager: true },
) as Record<string, string>;

const scripts = new Map<string, Promise<void>>();

function resolve(from: string, rel: string): string {
  const parts = from.split("/").slice(0, -1);
  for (const seg of rel.split("/")) {
    if (seg === "..") parts.pop();
    else if (seg !== ".") parts.push(seg);
  }
  return parts.join("/");
}

function loadScriptUrl(url: string, path: string): Promise<void> {
  return new Promise((resolve, reject) => {
    const script = document.createElement("script");
    script.src = url;
    script.async = false;
    script.onload = () => {
      script.remove();
      resolve();
    };
    script.onerror = () => {
      script.remove();
      reject(new Error(`Failed to load CodeMirror script: ${path}`));
    };
    document.head.append(script);
  });
}

function load(path: string): Promise<void> {
  let done = scripts.get(path);
  if (done) return done;
  done = (async () => {
    const url = urls[`${ROOT}${path}.js`];
    if (!url) throw new Error(`CodeMirror file not found: ${path}`);
    const src = await (await fetch(url)).text();
    const deps = src.match(/define\(\[([^\]]*)\]/)?.[1] ?? "";
    for (const dep of deps.matchAll(/"([^"]+)"/g)) await load(resolve(path, dep[1]));
    // Load via same-origin external `<script src>` so Tauri WebView2 CSP
    // (`script-src 'self' 'wasm-unsafe-eval'`) never blocks CodeMirror or its modes.
    await loadScriptUrl(url, path);
  })().catch((err) => {
    scripts.delete(path);
    throw err;
  });
  scripts.set(path, done);
  return done;
}

let core: Promise<CodeMirrorStatic> | null = null;

/** Load CodeMirror 5 core with mode metadata and `runMode`. */
export function codemirror(): Promise<CodeMirrorStatic> {
  core ??= (async () => {
    await load("lib/codemirror");
    await Promise.all([load("mode/meta"), load("addon/runmode/runmode")]);
    return (window as unknown as { CodeMirror: CodeMirrorStatic }).CodeMirror;
  })();
  return core;
}

/** Look up CodeMirror mode metadata for a code fence language string. */
export function modeInfo(cm: CodeMirrorStatic, lang: string): ModeInfo | undefined {
  const l = lang.trim();
  if (!l) return undefined;
  return cm.findModeByName(l) ?? cm.findModeByExtension(l.toLowerCase());
}

/** Load the mode script for `info`; returns the mode spec string. */
export async function loadMode(info: ModeInfo): Promise<string> {
  if (info.mode !== "null") await load(`mode/${info.mode}/${info.mode}`);
  return info.mime ?? info.mode;
}

/** Load a CodeMirror addon such as `selection/active-line`. */
export function loadAddon(path: string): Promise<void> {
  return load(`addon/${path}`);
}
