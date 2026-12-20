// Windows Typora 1 collapsible sidebar (`#typora-sidebar`) with side-by-side
// `Files` and `Outline` top tabs and an active bottom indicator.
//
// Adapted from Marpora (`web/src/chrome/Sidebar.tsx`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { createEffect, createSignal, For, on, Show } from "solid-js";
import { type Backend, type FileEntry, type FileTree, report } from "../ipc";
import { basename, splitName } from "./library";
import { type OutlineItem, saveSidebar, setUi, ui } from "./store";

export interface SidebarProps {
  backend: Backend;
  onOutlineClick(pos: number, index?: number): void;
  onOpenFile(path: string): void;
  onOpenMatch(path: string, line: number): void;
  selectedText(): string;
}

interface OutlineNode {
  item: OutlineItem;
  index: number;
  children: OutlineNode[];
}

export function outlineTree(items: OutlineItem[]): OutlineNode[] {
  const roots: OutlineNode[] = [];
  const stack: OutlineNode[] = [];
  items.forEach((item, index) => {
    const node: OutlineNode = { item, index, children: [] };
    while (stack.length && stack[stack.length - 1].item.level >= item.level) stack.pop();
    (stack.length ? stack[stack.length - 1].children : roots).push(node);
    stack.push(node);
  });
  return roots;
}

export function Sidebar(props: SidebarProps) {
  const [tree, setTree] = createSignal<FileTree | null>(null);
  const [filterText, setFilterText] = createSignal("");

  createEffect(() => saveSidebar());

  createEffect(
    on(
      () => [ui.sidebar, ui.sidebarTab, ui.libraryVersion] as const,
      ([open, tab]) => {
        if (open && tab === "files") {
          void props.backend.listFiles().then(setTree, report);
        }
      },
    ),
  );

  const openFolder = async () => {
    const next = await props.backend.openFolderDialog().catch(() => null);
    if (next) {
      setTree(next);
      setUi("libraryVersion", (v) => v + 1);
    }
  };

  const filteredEntries = (): FileEntry[] => {
    const entries = tree()?.entries ?? [];
    const q = filterText().trim().toLowerCase();
    if (!q) return entries;
    return entries.filter((e) => !e.isDir && e.name.toLowerCase().includes(q));
  };

  return (
    <aside
      id="typora-sidebar"
      class="stopselect sidebar-menu use-file-tree-style"
      classList={{
        "active-tab-files": ui.sidebarTab === "files",
        "active-tab-outline": ui.sidebarTab === "outline",
        "ty-no-mount-folder": tree() === null,
      }}
      aria-hidden={!ui.sidebar}
    >
      <div class="info-panel-tab-wrapper">
        <div class="info-panel-tab" role="tablist">
          <div
            class="sidebar-tab"
            id="sidepanel-segmented-input-files"
            role="tab"
            aria-selected={ui.sidebarTab === "files"}
            classList={{ active: ui.sidebarTab === "files" }}
            onClick={() => setUi("sidebarTab", "files")}
          >
            <div class="info-panel-tab-title">Files</div>
            <div class="info-panel-tab-border" />
          </div>
          <div
            class="sidebar-tab"
            id="sidepanel-segmented-input-outline"
            role="tab"
            aria-selected={ui.sidebarTab === "outline"}
            classList={{ active: ui.sidebarTab === "outline" }}
            onClick={() => setUi("sidebarTab", "outline")}
          >
            <div class="info-panel-tab-title">Outline</div>
            <div class="info-panel-tab-border" />
          </div>
        </div>
      </div>

      <div class="sidebar-content" id="sidebar-content">
        <div id="outline-content" class="outline-content sidebar-content-content" data-after-content="Outline is Empty.">
          <For each={outlineTree(ui.outline)}>
            {(node) => <OutlineEntry node={node} onClick={props.onOutlineClick} />}
          </For>
        </div>

        <div id="file-library" class="sidebar-content-content">
          <div id="file-library-search">
            <input
              id="file-library-search-input"
              type="search"
              placeholder="Search files..."
              spellcheck={false}
              value={filterText()}
              onInput={(e) => setFilterText(e.currentTarget.value)}
            />
          </div>
          <div id="file-library-tree" class="no-selection" data-after-content="No Folder is Opened." tabindex="0">
            <Show
              when={tree()}
              fallback={
                <div class="file-library-empty">
                  <button type="button" class="btn btn-default" id="sidebar-open-folder-btn" onClick={() => void openFolder()}>
                    Open Folder…
                  </button>
                </div>
              }
            >
              {(current) => (
                <>
                  <div class="file-library-node file-tree-node file-node-root" data-path={current().root}>
                    <div class="file-node-content">
                      <span class="file-node-title">{basename(current().root)}</span>
                    </div>
                  </div>
                  <For each={filteredEntries()}>
                    {(entry) => <TreeRow entry={entry} onOpenFile={props.onOpenFile} />}
                  </For>
                </>
              )}
            </Show>
          </div>
        </div>
      </div>

      <div class="sidebar-footer no-selection" id="ty-sidebar-footer">
        <div class="sidebar-footer-main-item" id="sidebar-menu-btn" onClick={() => void openFolder()}>
          <span class="sidebar-footer-main-item-label" id="sidebar-footer-main-item-label">
            {tree() ? basename(tree()!.root) : "Open Folder..."}
          </span>
        </div>
      </div>
    </aside>
  );
}

function TreeRow(props: { entry: FileEntry; onOpenFile(path: string): void }) {
  const [name, ext] = splitName(props.entry.name, props.entry.isDir);
  return (
    <div
      class="file-library-node file-tree-node"
      classList={{
        "file-library-file-node": !props.entry.isDir,
        active: props.entry.path === ui.path,
      }}
      data-path={props.entry.path}
      data-is-directory={String(props.entry.isDir)}
      style={{ "padding-left": `${Math.min(props.entry.depth, 8) * 14 + 10}px` }}
      onClick={() => {
        if (!props.entry.isDir) props.onOpenFile(props.entry.path);
      }}
    >
      <div class="file-node-content">
        <span class="file-node-title" title={props.entry.path}>
          <span class="file-node-title-name-part">{name}</span>
          <span class="file-node-title-ext-part">{ext}</span>
        </span>
      </div>
    </div>
  );
}

function OutlineEntry(props: { node: OutlineNode; onClick(pos: number, index?: number): void }) {
  const active = () => props.node.index === ui.activeHeading;
  return (
    <li
      class={`outline-item-wrapper outline-h${props.node.item.level}`}
      classList={{ "outline-item-single": !props.node.children.length }}
    >
      <div
        class="outline-item"
        classList={{ "outline-item-active": active() }}
        onClick={() => props.onClick(props.node.item.pos, props.node.index)}
      >
        <span class="outline-expander" />
        <span class="outline-label" classList={{ "outline-active": active() }}>
          {props.node.item.text || " "}
        </span>
      </div>
      <ul class="outline-children">
        <For each={props.node.children}>{(child) => <OutlineEntry node={child} onClick={props.onClick} />}</For>
      </ul>
    </li>
  );
}
