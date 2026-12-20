// Windows Typora 1 collapsible sidebar (`#typora-sidebar`) with side-by-side
// `Files` and `Outline` top tabs, full-bleed `.file-node-background` rows,
// drag-resizable edge (`#typora-sidebar-resizer`), and footer with folder menu.
//
// Adapted from Marpora (`web/src/chrome/Sidebar.tsx`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { createEffect, createSignal, For, on, onCleanup, onMount, Show } from "solid-js";
import { type Backend, type FileEntry, type FileTree, report } from "../ipc";
import { basename, splitName } from "./library";
import { type OutlineItem, saveSidebar, setUi, ui } from "./store";

const SIDEBAR_WIDTH_KEY = "jotter.sidebarWidth";
const DEFAULT_SIDEBAR_WIDTH = 280;
const MIN_SIDEBAR_WIDTH = 180;
const MAX_SIDEBAR_WIDTH = 520;

type SortOrder = "name-asc" | "name-desc";

function clampWidth(width: number): number {
  return Math.max(MIN_SIDEBAR_WIDTH, Math.min(MAX_SIDEBAR_WIDTH, Math.round(width)));
}

function savedSidebarWidth(): number {
  try {
    const raw = Number(localStorage.getItem(SIDEBAR_WIDTH_KEY));
    return Number.isFinite(raw) && raw >= MIN_SIDEBAR_WIDTH ? clampWidth(raw) : DEFAULT_SIDEBAR_WIDTH;
  } catch {
    return DEFAULT_SIDEBAR_WIDTH;
  }
}

function applySidebarWidth(width: number): void {
  document.documentElement.style.setProperty("--sidebar-width", `${clampWidth(width)}px`);
}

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
  const [sortOrder, setSortOrder] = createSignal<SortOrder>("name-asc");
  const [collapsedDirs, setCollapsedDirs] = createSignal<ReadonlySet<string>>(new Set());
  const [menuOpen, setMenuOpen] = createSignal(false);

  let filesMenuRef: HTMLUListElement | undefined;
  let menuBtnRef: HTMLButtonElement | undefined;

  onMount(() => {
    applySidebarWidth(savedSidebarWidth());
    const onMouseDown = (e: MouseEvent) => {
      if (!menuOpen()) return;
      const target = e.target as Node;
      if (!filesMenuRef?.contains(target) && !menuBtnRef?.contains(target)) {
        setMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (menuOpen() && e.key === "Escape") {
        setMenuOpen(false);
      }
    };
    document.addEventListener("mousedown", onMouseDown, true);
    document.addEventListener("keydown", onKeyDown, true);
    onCleanup(() => {
      document.removeEventListener("mousedown", onMouseDown, true);
      document.removeEventListener("keydown", onKeyDown, true);
    });
  });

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
    setMenuOpen(false);
    const next = await props.backend.openFolderDialog().catch(() => null);
    if (next) {
      setCollapsedDirs(new Set<string>());
      setTree(next);
      setUi("libraryVersion", (v) => v + 1);
    }
  };

  const refreshFolder = () => {
    setMenuOpen(false);
    setUi("libraryVersion", (v) => v + 1);
  };

  const toggleDir = (dirPath: string) => {
    setCollapsedDirs((prev) => {
      const next = new Set(prev);
      if (next.has(dirPath)) next.delete(dirPath);
      else next.add(dirPath);
      return next;
    });
  };

  const startResize = (e: MouseEvent) => {
    if (e.button !== 0) return;
    e.preventDefault();
    document.body.classList.add("ty-resizing-sidebar");
    const onMove = (ev: MouseEvent) => {
      applySidebarWidth(ev.clientX);
    };
    const onUp = (ev: MouseEvent) => {
      document.body.classList.remove("ty-resizing-sidebar");
      const finalWidth = clampWidth(ev.clientX);
      applySidebarWidth(finalWidth);
      try {
        localStorage.setItem(SIDEBAR_WIDTH_KEY, String(finalWidth));
      } catch {
        // Persist best-effort only.
      }
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  const visibleEntries = (): FileEntry[] => {
    const entries = tree()?.entries ?? [];
    const q = filterText().trim().toLowerCase();
    const order = sortOrder();

    if (q) {
      const matched = entries.filter((e) => !e.isDir && e.name.toLowerCase().includes(q));
      return order === "name-desc" ? [...matched].reverse() : matched;
    }

    const collapsed = collapsedDirs();
    const visible: FileEntry[] = [];
    let hiddenUnderDepth: number | null = null;
    for (const entry of entries) {
      if (hiddenUnderDepth !== null) {
        if (entry.depth > hiddenUnderDepth) continue;
        hiddenUnderDepth = null;
      }
      visible.push(entry);
      if (entry.isDir && collapsed.has(entry.path)) {
        hiddenUnderDepth = entry.depth;
      }
    }

    if (order === "name-desc") {
      // Reverse sibling order within flat top-level list when no subdirectories are present,
      // or sort by depth-preserving directory/name descending.
      const hasNested = visible.some((e) => e.depth > 0);
      if (!hasNested) {
        return [...visible].sort((a, b) => {
          if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
          return b.name.localeCompare(a.name, undefined, { sensitivity: "base" });
        });
      }
    }
    return visible;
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
      <div class="info-panel-tab-wrapper" role="tablist">
        <div
          class="info-panel-tab"
          id="info-panel-tab-file"
          role="tab"
          aria-selected={ui.sidebarTab === "files"}
          classList={{ active: ui.sidebarTab === "files" }}
          onClick={() => setUi("sidebarTab", "files")}
        >
          <div class="info-panel-tab-title">Files</div>
          <div class="info-panel-tab-border" />
        </div>
        <div
          class="info-panel-tab"
          id="info-panel-tab-outline"
          role="tab"
          aria-selected={ui.sidebarTab === "outline"}
          classList={{ active: ui.sidebarTab === "outline" }}
          onClick={() => setUi("sidebarTab", "outline")}
        >
          <div class="info-panel-tab-title">Outline</div>
          <div class="info-panel-tab-border" />
        </div>
      </div>

      <div class="sidebar-content" id="sidebar-content">
        <div id="outline-content" class="outline-content sidebar-content-content" data-after-content="Outline is Empty.">
          <For each={outlineTree(ui.outline)}>
            {(node) => <OutlineEntry node={node} onClick={props.onOutlineClick} />}
          </For>
        </div>

        <div id="file-library" class="sidebar-content-content">
          <Show when={tree()}>
            <div id="file-library-search">
              <div class="ty-sidebar-search-input-wrap">
                <SearchIcon />
                <input
                  id="file-library-search-input"
                  type="text"
                  placeholder="Search"
                  spellcheck={false}
                  value={filterText()}
                  onInput={(e) => setFilterText(e.currentTarget.value)}
                />
                <Show when={filterText().length > 0}>
                  <button
                    type="button"
                    class="ty-sidebar-search-clear"
                    aria-label="Clear search"
                    onClick={() => setFilterText("")}
                  >
                    ×
                  </button>
                </Show>
              </div>
            </div>
          </Show>
          <div id="file-library-tree" class="no-selection" data-after-content="No Folder is Opened." tabindex="0">
            <Show
              when={tree()}
              fallback={<div class="file-library-empty">No Folder is Opened.</div>}
            >
              {(current) => (
                <>
                  <div class="file-library-node file-tree-node file-node-root file-node-expanded" data-path={current().root}>
                    <div class="file-node-background" />
                    <div class="file-node-content">
                      <span class="file-node-title">{basename(current().root)}</span>
                    </div>
                  </div>
                  <For each={visibleEntries()}>
                    {(entry) => (
                      <TreeRow
                        entry={entry}
                        collapsed={collapsedDirs().has(entry.path)}
                        onToggleDir={toggleDir}
                        onOpenFile={props.onOpenFile}
                      />
                    )}
                  </For>
                </>
              )}
            </Show>
          </div>
        </div>
      </div>

      <div class="sidebar-footer no-selection" id="ty-sidebar-footer">
        <Show when={menuOpen()}>
          <ul
            ref={filesMenuRef}
            id="sidebar-files-menu"
            class="dropdown-menu"
            role="menu"
          >
            <li role="menuitem">
              <a
                href="#open-folder"
                onClick={(e) => {
                  e.preventDefault();
                  void openFolder();
                }}
              >
                Open Folder...
              </a>
            </li>
            <Show when={tree()}>
              <li role="menuitem">
                <a
                  href="#refresh-folder"
                  onClick={(e) => {
                    e.preventDefault();
                    refreshFolder();
                  }}
                >
                  Refresh Folder
                </a>
              </li>
              <li class="divider" />
              <li class="menuitem-group-label show">Sort</li>
              <li class="ty-sidebar-sort-row">
                <button
                  type="button"
                  class="ty-side-sort-btn"
                  classList={{ active: sortOrder() === "name-asc" }}
                  onClick={() => {
                    setSortOrder("name-asc");
                    setMenuOpen(false);
                  }}
                >
                  Name A–Z
                </button>
                <button
                  type="button"
                  class="ty-side-sort-btn"
                  classList={{ active: sortOrder() === "name-desc" }}
                  onClick={() => {
                    setSortOrder("name-desc");
                    setMenuOpen(false);
                  }}
                >
                  Name Z–A
                </button>
              </li>
            </Show>
          </ul>
        </Show>

        <div
          class="sidebar-footer-item sidebar-footer-main-item"
          id="sidebar-menu-btn"
          onClick={() => void openFolder()}
        >
          <span class="sidebar-footer-main-item-label" id="sidebar-footer-main-item-label">
            {tree() ? basename(tree()!.root) : "Open Folder..."}
          </span>
        </div>
        <button
          ref={menuBtnRef}
          type="button"
          class="sidebar-footer-item sidebar-footer-menu-btn"
          id="sidebar-files-menu-btn"
          title="More Options"
          aria-label="Folder Menu"
          aria-haspopup="menu"
          aria-expanded={menuOpen()}
          onClick={() => setMenuOpen((v) => !v)}
        >
          <MoreVerticalIcon />
        </button>
      </div>

      <div
        id="typora-sidebar-resizer"
        class="typora-sidebar-resizer"
        onMouseDown={startResize}
      />
    </aside>
  );
}

function TreeRow(props: {
  entry: FileEntry;
  collapsed: boolean;
  onToggleDir(path: string): void;
  onOpenFile(path: string): void;
}) {
  const [name, ext] = splitName(props.entry.name, props.entry.isDir);
  const indentPx = () => Math.min(props.entry.depth, 8) * 14 + 14;
  return (
    <div
      class="file-library-node file-tree-node"
      classList={{
        "file-library-file-node": !props.entry.isDir,
        "file-node-expanded": props.entry.isDir && !props.collapsed,
        "file-node-collapsed": props.entry.isDir && props.collapsed,
        active: props.entry.path === ui.path,
      }}
      data-path={props.entry.path}
      data-is-directory={String(props.entry.isDir)}
      onClick={() => {
        if (props.entry.isDir) props.onToggleDir(props.entry.path);
        else props.onOpenFile(props.entry.path);
      }}
    >
      <div class="file-node-background" />
      <div class="file-node-content" style={{ "padding-left": `${indentPx()}px` }}>
        <Show when={props.entry.isDir}>
          <span class="file-node-open-state" aria-hidden="true">
            <DirCaretIcon collapsed={props.collapsed} />
          </span>
        </Show>
        <span class="file-node-title" title={props.entry.path}>
          <span class="file-node-title-name-part">{name}</span>
          <span class="file-node-title-ext-part">{ext}</span>
        </span>
      </div>
    </div>
  );
}

function OutlineEntry(props: { node: OutlineNode; onClick(pos: number, index?: number): void }) {
  const [collapsed, setCollapsed] = createSignal(false);
  const active = () => props.node.index === ui.activeHeading;
  const hasChildren = () => props.node.children.length > 0;
  return (
    <li
      class={`outline-item-wrapper outline-h${props.node.item.level}`}
      classList={{
        "outline-item-single": !hasChildren(),
        "outline-item-open": hasChildren() && !collapsed(),
      }}
    >
      <div
        class="outline-item"
        classList={{ "outline-item-active": active() }}
        onClick={() => props.onClick(props.node.item.pos, props.node.index)}
      >
        <span
          class="outline-expander"
          onClick={(e) => {
            if (!hasChildren()) return;
            e.stopPropagation();
            setCollapsed((v) => !v);
          }}
        >
          <Show when={hasChildren()}>
            <DirCaretIcon collapsed={collapsed()} />
          </Show>
        </span>
        <span class="outline-label" classList={{ "outline-active": active() }}>
          {props.node.item.text || " "}
        </span>
      </div>
      <Show when={!collapsed()}>
        <ul class="outline-children">
          <For each={props.node.children}>{(child) => <OutlineEntry node={child} onClick={props.onClick} />}</For>
        </ul>
      </Show>
    </li>
  );
}

function MoreVerticalIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
      <circle cx="8" cy="3.5" r="1.25" />
      <circle cx="8" cy="8" r="1.25" />
      <circle cx="8" cy="12.5" r="1.25" />
    </svg>
  );
}

function DirCaretIcon(props: { collapsed: boolean }) {
  return (
    <svg
      width="10"
      height="10"
      viewBox="0 0 10 10"
      fill="currentColor"
      class="ty-caret-icon"
      classList={{ collapsed: props.collapsed }}
      aria-hidden="true"
    >
      <path d="M2.2 3.2 5 6.8l2.8-3.6z" />
    </svg>
  );
}

function SearchIcon() {
  return (
    <svg
      class="ty-sidebar-search-icon"
      width="12"
      height="12"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      stroke-width="1.6"
      stroke-linecap="round"
      aria-hidden="true"
    >
      <circle cx="7" cy="7" r="4.8" />
      <path d="m10.8 10.8 3.2 3.2" />
    </svg>
  );
}
