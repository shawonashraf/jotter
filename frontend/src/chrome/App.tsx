// Typora 1 single-pane window chrome.
// Intentionally omits any top formatting toolbar (`#toolbar`) and any split
// preview iframe (`iframe#preview`).
//
// Adapted from Marpora (`web/src/chrome/App.tsx`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { createEffect, Show } from "solid-js";
import type { Backend } from "../ipc";
import { CloseDialog } from "./CloseDialog";
import { QuickOpen } from "./QuickOpen";
import type { Search } from "./search";
import { SearchPanel } from "./SearchPanel";
import { Sidebar } from "./Sidebar";
import { ui } from "./store";
import { TableDialog } from "./TableDialog";
import { WordCount } from "./WordCount";

export interface ChromeProps {
  backend: Backend;
  onOutlineClick(pos: number, index?: number): void;
  onOpenFile(path: string): void;
  onOpenMatch(path: string, line: number): void;
  selectedText(): string;
  onToggleSidebar(): void;
  onToggleSource(): void;
  mountEditor(el: HTMLElement): void;
  mountSource(el: HTMLElement): void;
  search: Search;
  onInsertTable(cols: number, rows: number): void;
  onCloseSave?(): void | Promise<void>;
  onCloseDiscard?(): void | Promise<void>;
  onCloseCancel?(): void | Promise<void>;
}

export function App(props: ChromeProps) {
  createEffect(() => {
    document.body.classList.toggle("on-search-panel-open", ui.search.open);
    document.body.classList.toggle("on-replace-panel-open", ui.search.open && ui.search.replace);
    document.body.classList.toggle("pin-outline", ui.sidebar);
    document.body.classList.toggle("typora-sourceview-on", ui.sourceMode);
    document.body.classList.toggle("on-focus-mode", ui.focusMode);
    document.body.classList.toggle("ty-show-status-bar", ui.showStatusBar);
  });

  return (
    <>
      <SearchPanel search={props.search} />
      <Sidebar
        backend={props.backend}
        onOutlineClick={props.onOutlineClick}
        onOpenFile={props.onOpenFile}
        onOpenMatch={props.onOpenMatch}
        selectedText={props.selectedText}
      />
      <QuickOpen backend={props.backend} onOpenFile={props.onOpenFile} />
      <Show when={ui.tableDialog}>
        <TableDialog onInsert={props.onInsertTable} />
      </Show>
      <Show when={ui.closeDialog}>
        <CloseDialog
          onSave={() => props.onCloseSave?.()}
          onDiscard={() => props.onCloseDiscard?.()}
          onCancel={() => props.onCloseCancel?.()}
        />
      </Show>
      <content>
        <div id="write" ref={(el) => props.mountEditor(el)} />
        <div id="typora-source" ref={(el) => props.mountSource(el)} />
      </content>
      <footer class="ty-footer" id="footer" style={{ display: ui.showStatusBar ? "flex" : "none" }}>
        <button
          type="button"
          class="footer-item footer-btn"
          id="sidebar-btn"
          title="Toggle Sidebar (Ctrl+Shift+L)"
          aria-label="Toggle Sidebar"
          onClick={() => props.onToggleSidebar()}
        >
          {"<"}
        </button>
        <button
          type="button"
          class="footer-item footer-btn"
          id="toggle-sourceview-btn"
          classList={{ active: ui.sourceMode }}
          title="Source Code Mode (Ctrl+/)"
          aria-label="Toggle Source Code Mode"
          onClick={() => props.onToggleSource()}
        >
          {"</>"}
        </button>
        <span class="footer-spacer" />
        <WordCount />
      </footer>
    </>
  );
}
