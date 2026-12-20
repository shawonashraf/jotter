// Assembles the Typora 1 ProseMirror WYSIWYG editor and exposes `EditorHandle`.
//
// Adapted from Marpora (`web/src/editor/editor.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { dropCursor } from "prosemirror-dropcursor";
import { gapCursor } from "prosemirror-gapcursor";
import { history } from "prosemirror-history";
import { Node as PMNode } from "prosemirror-model";
import { EditorState, type Plugin, type Transaction } from "prosemirror-state";
import { EditorView } from "prosemirror-view";
import type { Backend, RemotePatch } from "../ipc";
import { parseMarkdown } from "../md";
import { alertPlugin } from "./alert";
import { type ClipboardOptions, clipboardPlugin } from "./clipboard";
import { commands } from "./commands";
import { highlightPlugin } from "./fence";
import { focusPlugin } from "./focus";
import { htmlPlugins } from "./html";
import { markdownInputRules } from "./inputrules";
import { baseKeys, typoraKeymap } from "./keymap";
import { type LinkOptions, linksPlugin } from "./links";
import { mathPlugin } from "./mathblock";
import { hiddenSourceKeys } from "./navigation";
import { nodeViews, tocPlugin, type ViewContext } from "./nodeviews";
import { readonlyPlugin, setReadonly } from "./readonly";
import { revealPlugin } from "./reveal";
import { schema } from "./schema";
import { searchPlugin } from "./search";
import { DocSync, remoteHighlightPlugin, remoteMeta } from "./sync";
import { tablePlugin } from "./table";
import { tasksPlugin } from "./tasks";
import { whitespacePlugin } from "./whitespace";

export interface EditorOpts extends ViewContext, ClipboardOptions, LinkOptions {
  doc: PMNode;
  version?: number;
  backend?: Backend;
  plugins?: Plugin[];
  focusMode?: boolean;
  typewriterMode?: boolean;
  readOnly?: boolean;
  onChange?: (view: EditorView, tr: Transaction) => void;
  onDirtyChange?: (dirty: boolean) => void;
  onModeChange?: (mode: "wysiwyg" | "source") => Promise<void>;
}

export interface EditorHandle {
  view: EditorView;
  sync: DocSync | null;
  loadDoc(source: string, version: number): void;
  applyRemotePatch(patch: RemotePatch): Promise<void>;
  setMode(mode: "wysiwyg" | "source"): Promise<void>;
  toggleFocus(on?: boolean): boolean;
  toggleTypewriter(on?: boolean): boolean;
  setReadOnly(on: boolean): void;
  execCommand(id: string): boolean;
  destroy(): void;
}

function centerActiveBlock(view: EditorView): void {
  const container = view.dom.closest("content");
  if (!container) return;
  const active = view.dom.querySelector<HTMLElement>(".md-focus");
  const target = active ?? view.dom;
  const cRect = container.getBoundingClientRect();
  let targetCenter: number;
  try {
    const coords = view.coordsAtPos(view.state.selection.head);
    targetCenter = (coords.top + coords.bottom) / 2;
  } catch {
    const tRect = target.getBoundingClientRect();
    targetCenter = tRect.top + tRect.height / 2;
  }
  const containerCenter = cRect.top + cRect.height / 2;
  container.scrollTop += targetCenter - containerCenter;
}

export function createEditor(mount: HTMLElement, opts: EditorOpts): EditorHandle {
  const sync = opts.backend
    ? new DocSync(opts.backend, opts.doc, opts.version ?? 0, {
        onDirtyChange: opts.onDirtyChange,
      })
    : null;

  let focusMode = Boolean(opts.focusMode);
  let typewriterMode = Boolean(opts.typewriterMode);

  const state = EditorState.create({
    doc: opts.doc,
    plugins: [
      readonlyPlugin,
      markdownInputRules(),
      typoraKeymap(),
      hiddenSourceKeys,
      baseKeys,
      history(),
      dropCursor(),
      gapCursor(),
      revealPlugin,
      tasksPlugin,
      focusPlugin,
      tocPlugin,
      highlightPlugin,
      mathPlugin,
      ...htmlPlugins,
      searchPlugin,
      tablePlugin,
      alertPlugin,
      whitespacePlugin,
      remoteHighlightPlugin(),
      clipboardPlugin(opts),
      linksPlugin(opts),
      ...(sync ? [sync.plugin()] : []),
      ...(opts.plugins ?? []),
    ],
  });

  const view: EditorView = new EditorView(
    { mount },
    {
      state,
      nodeViews: nodeViews(opts),
      attributes: { id: "write", class: "enable-diagrams", spellcheck: "true" },
      dispatchTransaction(tr) {
        view.updateState(view.state.apply(tr));
        if (tr.docChanged || tr.selectionSet) {
          opts.onChange?.(view, tr);
          if (typewriterMode) {
            requestAnimationFrame(() => {
              if (!view.isDestroyed && typewriterMode) centerActiveBlock(view);
            });
          }
        }
      },
    },
  );

  document.body.classList.toggle("on-focus-mode", focusMode);
  document.body.classList.toggle("ty-on-typewriter-mode", typewriterMode);
  if (opts.readOnly) setReadonly(view, true);

  const loadDoc = (source: string, version: number): void => {
    const parsed = parseMarkdown(source);
    const doc = PMNode.fromJSON(schema, parsed.doc);
    const tr = view.state.tr
      .replaceWith(0, view.state.doc.content.size, doc.content)
      .setMeta(remoteMeta, true)
      .setMeta("addToHistory", false);
    view.dispatch(tr);
    sync?.reset(view.state.doc, version);
  };

  const applyRemotePatch = async (patch: RemotePatch): Promise<void> => {
    if (sync) await sync.applyRemote(patch);
  };

  const setMode = async (mode: "wysiwyg" | "source"): Promise<void> => {
    if (opts.onModeChange) {
      await opts.onModeChange(mode);
      return;
    }
    document.body.classList.toggle("typora-sourceview-on", mode === "source");
  };

  const toggleFocus = (on?: boolean): boolean => {
    focusMode = on ?? !focusMode;
    document.body.classList.toggle("on-focus-mode", focusMode);
    return focusMode;
  };

  const toggleTypewriter = (on?: boolean): boolean => {
    typewriterMode = on ?? !typewriterMode;
    document.body.classList.toggle("ty-on-typewriter-mode", typewriterMode);
    if (typewriterMode) centerActiveBlock(view);
    return typewriterMode;
  };

  const handle: EditorHandle = {
    view,
    sync,
    loadDoc,
    applyRemotePatch,
    setMode,
    toggleFocus,
    toggleTypewriter,
    setReadOnly: (on: boolean) => setReadonly(view, on),
    execCommand: (id: string) => runCommand(view, id),
    destroy: () => view.destroy(),
  };
  return handle;
}

/** Rebuild node views (e.g. after Task 8 registers MathJax 4 or diagram renderers). */
export function redraw(view: EditorView, ctx: ViewContext): void {
  view.setProps({ nodeViews: nodeViews(ctx) });
}

export function runCommand(view: EditorView, id: string): boolean {
  const cmd = commands[id];
  if (!cmd) return false;
  const done = cmd(view.state, view.dispatch, view);
  view.focus();
  return done;
}
