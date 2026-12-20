// View › Read-Only Mode: blocks local document mutations (typing, paste, commands,
// and node view inputs) while allowing remote/disk updates carrying `remoteMeta`.
//
// Adapted from Marpora (`web/src/editor/readonly.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { type EditorState, Plugin, PluginKey, type Transaction } from "prosemirror-state";
import type { EditorView } from "prosemirror-view";
import { remoteMeta } from "./sync";

const readonlyKey = new PluginKey<boolean>("jotter-readonly");

export function isReadonly(state: EditorState): boolean {
  return readonlyKey.getState(state) ?? false;
}

export function setReadonly(view: EditorView, on: boolean): void {
  view.dispatch(view.state.tr.setMeta(readonlyKey, on).setMeta("addToHistory", false));
}

function fromOutside(tr: Transaction): boolean {
  const root = (tr.getMeta("appendedTransaction") as Transaction | undefined) ?? tr;
  return Boolean(root.getMeta(remoteMeta));
}

export const readonlyPlugin = new Plugin<boolean>({
  key: readonlyKey,
  state: {
    init: () => false,
    apply: (tr, on) => (tr.getMeta(readonlyKey) as boolean | undefined) ?? on,
  },
  filterTransaction: (tr, state) => !tr.docChanged || !isReadonly(state) || fromOutside(tr),
  props: {
    editable: (state) => !isReadonly(state),
  },
  view(view) {
    const stop = (e: Event) => {
      if (!view.editable) e.preventDefault();
    };
    view.dom.addEventListener("beforeinput", stop, true);
    return { destroy: () => view.dom.removeEventListener("beforeinput", stop, true) };
  },
});
