// Task list checkboxes (`li.task-list-item > input + p`) and dynamic `ul.task-list`
// decoration so toggling a bullet item into a task item immediately updates the list class.
//
// Adapted from Marpora (`web/src/editor/tasks.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { Plugin, PluginKey } from "prosemirror-state";
import { Decoration, type DecorationSet, type EditorView } from "prosemirror-view";
import { type Build, buildAll, changedRanges, rebuild } from "./blockwise";

function checkbox(checked: boolean) {
  return (view: EditorView, getPos: () => number | undefined) => {
    const input = document.createElement("input");
    input.type = "checkbox";
    input.checked = checked;
    input.contentEditable = "false";
    input.addEventListener("mousedown", (e) => e.preventDefault());
    input.addEventListener("click", (e) => {
      e.preventDefault();
      if (!view.editable) return;
      const pos = getPos();
      if (pos === undefined) return;
      const itemPos = pos - 1;
      const item = view.state.doc.nodeAt(itemPos);
      if (!item || item.type.name !== "list_item") return;
      view.dispatch(
        view.state.tr.setNodeMarkup(itemPos, null, { ...item.attrs, checked: !item.attrs.checked }),
      );
    });
    return input;
  };
}

const build: Build = (doc, from, to) => {
  const decos: Decoration[] = [];
  doc.nodesBetween(from, to, (node, pos) => {
    if (node.type.name === "bullet_list") {
      let hasTask = false;
      node.forEach((child) => {
        if (child.type.name === "list_item" && child.attrs.checked !== null) hasTask = true;
      });
      if (hasTask) {
        decos.push(Decoration.node(pos, pos + node.nodeSize, { class: "task-list" }));
      }
      return true;
    }
    if (node.type.name === "list_item" && node.attrs.checked !== null) {
      decos.push(
        Decoration.widget(pos + 1, checkbox(Boolean(node.attrs.checked)), {
          side: -1,
          ignoreSelection: true,
          key: `task:${node.attrs.checked}`,
        }),
      );
    }
    return !node.isTextblock;
  });
  return decos;
};

const key = new PluginKey<DecorationSet>("jotter-tasks");

export const tasksPlugin = new Plugin<DecorationSet>({
  key,
  state: {
    init: (_, state) => buildAll(state.doc, build),
    apply: (tr, old) => (tr.docChanged ? rebuild(old, tr, changedRanges(tr), build) : old),
  },
  props: {
    decorations: (state) => key.getState(state),
  },
});
