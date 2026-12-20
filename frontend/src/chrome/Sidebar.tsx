// Windows Typora 1 collapsible sidebar (`#typora-sidebar`) with side-by-side
// `Files` and `Outline` top tabs, full-bleed `.file-node-background` rows,
// right-click file/folder context menu (create, rename, delete), drag-resizable
// edge (`#typora-sidebar-resizer`), and footer with folder menu.
//
// Adapted from Marpora (`web/src/chrome/Sidebar.tsx`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { createEffect, createSignal, For, on, onCleanup, onMount, Show } from "solid-js";
import { type Backend, type DocumentSnapshot, type FileEntry, type FileTree, report } from "../ipc";
import { basename, splitName } from "./library";
import { type OutlineItem, saveSidebar, setUi, ui } from "./store";

const SIDEBAR_WIDTH_KEY = "jotter.sidebarWidth";
const DEFAULT_SIDEBAR_WIDTH = 280;
const MIN_SIDEBAR_WIDTH = 180;
const MAX_SIDEBAR_WIDTH = 520;

type SortOrder = "name-asc" | "name-desc";

interface ContextMenuState {
  x: number;
  y: number;
  parentDir: string;
  target: FileEntry | null;
}

interface PendingCreate {
  kind: "file" | "folder";
  parentDir: string;
  depth: number;
}

interface PendingDelete {
  path: string;
  name: string;
  isDir: boolean;
}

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

function parentDirOf(path: string, root: string): string {
  const idx = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return idx > 0 ? path.slice(0, idx) : root;
}

export interface SidebarProps {
  backend: Backend;
  onOutlineClick(pos: number, index?: number): void;
  onOpenFile(path: string): void;
  onOpenMatch(path: string, line: number): void;
  onDocumentSync?(doc: DocumentSnapshot): void;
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
  const [contextMenu, setContextMenu] = createSignal<ContextMenuState | null>(null);
  const [renamingPath, setRenamingPath] = createSignal<string | null>(null);
  const [pendingCreate, setPendingCreate] = createSignal<PendingCreate | null>(null);
  const [pendingDelete, setPendingDelete] = createSignal<PendingDelete | null>(null);
  const [errorMsg, setErrorMsg] = createSignal<string | null>(null);

  let filesMenuRef: HTMLUListElement | undefined;
  let menuBtnRef: HTMLButtonElement | undefined;
  let ctxMenuRef: HTMLUListElement | undefined;

  onMount(() => {
    applySidebarWidth(savedSidebarWidth());
    const onMouseDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (menuOpen() && !filesMenuRef?.contains(target) && !menuBtnRef?.contains(target)) {
        setMenuOpen(false);
      }
      if (contextMenu() && !ctxMenuRef?.contains(target)) {
        setContextMenu(null);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      if (menuOpen()) setMenuOpen(false);
      if (contextMenu()) setContextMenu(null);
      if (pendingDelete()) setPendingDelete(null);
    };
    document.addEventListener("mousedown", onMouseDown, true);
    document.addEventListener("keydown", onKeyDown, true);
    onCleanup(() => {
      document.removeEventListener("mousedown", onMouseDown, true);
      document.removeEventListener("keydown", onKeyDown, true);
    });
  });

  createEffect(() => saveSidebar());

  const reloadTree = () => {
    void props.backend.listFiles().then(setTree, report);
  };

  createEffect(
    on(
      () => [ui.sidebar, ui.sidebarTab, ui.libraryVersion] as const,
      ([open, tab]) => {
        if (open && tab === "files") {
          reloadTree();
        }
      },
    ),
  );

  const openFolder = async () => {
    setMenuOpen(false);
    setContextMenu(null);
    setErrorMsg(null);
    const next = await props.backend.openFolderDialog().catch(() => null);
    if (next) {
      setCollapsedDirs(new Set<string>());
      setTree(next);
      setUi("libraryVersion", (v) => v + 1);
    }
  };

  const refreshFolder = () => {
    setMenuOpen(false);
    setErrorMsg(null);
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

  const ensureDirExpanded = (dirPath: string) => {
    setCollapsedDirs((prev) => {
      if (!prev.has(dirPath)) return prev;
      const next = new Set(prev);
      next.delete(dirPath);
      return next;
    });
  };

  const openContextMenu = (e: MouseEvent, target: FileEntry | null) => {
    const currentTree = tree();
    if (!currentTree) return;
    e.preventDefault();
    e.stopPropagation();
    setMenuOpen(false);
    setErrorMsg(null);
    const parentDir = target
      ? target.isDir
        ? target.path
        : parentDirOf(target.path, currentTree.root)
      : currentTree.root;
    const menuWidth = 170;
    const menuHeight = target ? 136 : 74;
    const x = Math.max(4, Math.min(e.clientX, Math.max(4, window.innerWidth - menuWidth - 8)));
    const y = Math.max(4, Math.min(e.clientY, Math.max(4, window.innerHeight - menuHeight - 8)));
    setContextMenu({ x, y, parentDir, target });
  };

  const startCreate = (kind: "file" | "folder", parentDir: string) => {
    const currentTree = tree();
    if (!currentTree) return;
    setContextMenu(null);
    setRenamingPath(null);
    setErrorMsg(null);
    ensureDirExpanded(parentDir);
    const parentEntry = currentTree.entries.find((e) => e.path === parentDir);
    const depth = parentDir === currentTree.root ? 0 : parentEntry ? parentEntry.depth + 1 : 0;
    setPendingCreate({ kind, parentDir, depth });
  };

  const commitCreate = async (rawName: string) => {
    const pending = pendingCreate();
    setPendingCreate(null);
    const name = rawName.trim();
    if (!pending || !name) return;
    setErrorMsg(null);
    try {
      if (pending.kind === "file") {
        const createdPath = await props.backend.createFile(pending.parentDir, name);
        setUi("libraryVersion", (v) => v + 1);
        reloadTree();
        props.onOpenFile(createdPath);
      } else {
        await props.backend.createFolder(pending.parentDir, name);
        setUi("libraryVersion", (v) => v + 1);
        reloadTree();
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
      report(err);
    }
  };

  const startRename = (entry: FileEntry) => {
    setContextMenu(null);
    setPendingCreate(null);
    setErrorMsg(null);
    setRenamingPath(entry.path);
  };

  const commitRename = async (entry: FileEntry, rawName: string) => {
    setRenamingPath(null);
    const nextName = rawName.trim();
    if (!nextName || nextName === entry.name) return;
    setErrorMsg(null);
    try {
      const outcome = await props.backend.renameEntry(entry.path, nextName);
      if (outcome.currentDocument) {
        props.onDocumentSync?.(outcome.currentDocument);
      }
      setUi("libraryVersion", (v) => v + 1);
      reloadTree();
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
      report(err);
    }
  };

  const requestDelete = (entry: FileEntry) => {
    setContextMenu(null);
    setPendingCreate(null);
    setRenamingPath(null);
    setErrorMsg(null);
    setPendingDelete({ path: entry.path, name: entry.name, isDir: entry.isDir });
  };

  const confirmDelete = async () => {
    const target = pendingDelete();
    setPendingDelete(null);
    if (!target) return;
    setErrorMsg(null);
    try {
      const outcome = await props.backend.deleteEntry(target.path);
      if (outcome.currentDocument) {
        props.onDocumentSync?.(outcome.currentDocument);
      }
      setUi("libraryVersion", (v) => v + 1);
      reloadTree();
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
      report(err);
    }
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
    <>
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
          <Show when={errorMsg()}>
            {(msg) => (
              <div class="ty-sidebar-error" role="alert">
                <span>{msg()}</span>
                <button
                  type="button"
                  class="ty-sidebar-error-close"
                  aria-label="Dismiss error"
                  onClick={() => setErrorMsg(null)}
                >
                  ×
                </button>
              </div>
            )}
          </Show>
          <div
            id="file-library-tree"
            class="no-selection"
            data-after-content="No Folder is Opened."
            tabindex="0"
            onContextMenu={(e) => openContextMenu(e, null)}
          >
            <Show
              when={tree()}
              fallback={<div class="file-library-empty">No Folder is Opened.</div>}
            >
              {(current) => (
                <>
                  <div
                    class="file-library-node file-tree-node file-node-root file-node-expanded"
                    data-path={current().root}
                    onContextMenu={(e) => openContextMenu(e, null)}
                  >
                    <div class="file-node-background" />
                    <div class="file-node-content">
                      <span class="file-node-title">{basename(current().root)}</span>
                    </div>
                  </div>
                  <Show when={pendingCreate()?.parentDir === current().root ? pendingCreate() : null}>
                    {(creating) => (
                      <InlineCreateRow
                        kind={creating().kind}
                        depth={creating().depth}
                        onCommit={(name) => void commitCreate(name)}
                        onCancel={() => setPendingCreate(null)}
                      />
                    )}
                  </Show>
                  <For each={visibleEntries()}>
                    {(entry) => (
                      <>
                        <TreeRow
                          entry={entry}
                          collapsed={collapsedDirs().has(entry.path)}
                          renaming={renamingPath() === entry.path}
                          onToggleDir={toggleDir}
                          onOpenFile={props.onOpenFile}
                          onContextMenu={(e) => openContextMenu(e, entry)}
                          onCommitRename={(nextName) => void commitRename(entry, nextName)}
                          onCancelRename={() => setRenamingPath(null)}
                        />
                        <Show
                          when={
                            entry.isDir && pendingCreate()?.parentDir === entry.path
                              ? pendingCreate()
                              : null
                          }
                        >
                          {(creating) => (
                            <InlineCreateRow
                              kind={creating().kind}
                              depth={creating().depth}
                              onCommit={(name) => void commitCreate(name)}
                              onCancel={() => setPendingCreate(null)}
                            />
                          )}
                        </Show>
                      </>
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

    <Show when={contextMenu()}>
      {(ctx) => (
        <ul
          ref={ctxMenuRef}
          id="file-library-context-menu"
          class="dropdown-menu ty-file-context-menu"
          role="menu"
          style={{ left: `${ctx().x}px`, top: `${ctx().y}px` }}
        >
          <li role="menuitem">
            <button
              type="button"
              id="ctx-new-file"
              class="ty-context-menu-btn"
              onClick={() => startCreate("file", ctx().parentDir)}
            >
              New File
            </button>
          </li>
          <li role="menuitem">
            <button
              type="button"
              id="ctx-new-folder"
              class="ty-context-menu-btn"
              onClick={() => startCreate("folder", ctx().parentDir)}
            >
              New Folder
            </button>
          </li>
          <Show when={ctx().target}>
            {(target) => (
              <>
                <li class="divider" />
                <li role="menuitem">
                  <button
                    type="button"
                    id="ctx-rename"
                    class="ty-context-menu-btn"
                    onClick={() => startRename(target())}
                  >
                    Rename
                  </button>
                </li>
                <li role="menuitem">
                  <button
                    type="button"
                    id="ctx-delete"
                    class="ty-context-menu-btn ty-context-menu-danger"
                    onClick={() => requestDelete(target())}
                  >
                    Delete
                  </button>
                </li>
              </>
            )}
          </Show>
        </ul>
      )}
    </Show>

    <Show when={pendingDelete()}>
      {(del) => (
        <DeleteConfirmDialog
          name={del().name}
          isDir={del().isDir}
          onConfirm={() => void confirmDelete()}
          onCancel={() => setPendingDelete(null)}
        />
      )}
    </Show>
    </>
  );
}

function InlineCreateRow(props: {
  kind: "file" | "folder";
  depth: number;
  onCommit(name: string): void;
  onCancel(): void;
}) {
  let inputRef!: HTMLInputElement;
  let settled = false;
  const indentPx = () => Math.min(props.depth, 8) * 14 + 14;

  const commit = () => {
    if (settled) return;
    settled = true;
    const val = inputRef.value.trim();
    if (val) props.onCommit(val);
    else props.onCancel();
  };

  const cancel = () => {
    if (settled) return;
    settled = true;
    props.onCancel();
  };

  onMount(() => {
    requestAnimationFrame(() => {
      inputRef?.focus();
    });
  });

  return (
    <div class="file-library-node file-tree-node ty-inline-create-row">
      <div class="file-node-background" />
      <div class="file-node-content" style={{ "padding-left": `${indentPx()}px` }}>
        <input
          ref={inputRef}
          type="text"
          class="file-tree-rename-input"
          placeholder={props.kind === "file" ? "Untitled.md" : "New Folder"}
          spellcheck={false}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              commit();
            } else if (e.key === "Escape") {
              e.preventDefault();
              e.stopPropagation();
              cancel();
            }
          }}
          onBlur={() => commit()}
        />
      </div>
    </div>
  );
}

function TreeRow(props: {
  entry: FileEntry;
  collapsed: boolean;
  renaming: boolean;
  onToggleDir(path: string): void;
  onOpenFile(path: string): void;
  onContextMenu(e: MouseEvent): void;
  onCommitRename(newName: string): void;
  onCancelRename(): void;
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
        if (props.renaming) return;
        if (props.entry.isDir) props.onToggleDir(props.entry.path);
        else props.onOpenFile(props.entry.path);
      }}
      onContextMenu={(e) => props.onContextMenu(e)}
    >
      <div class="file-node-background" />
      <div class="file-node-content" style={{ "padding-left": `${indentPx()}px` }}>
        <Show when={props.entry.isDir}>
          <span class="file-node-open-state" aria-hidden="true">
            <DirCaretIcon collapsed={props.collapsed} />
          </span>
        </Show>
        <Show
          when={props.renaming}
          fallback={
            <span class="file-node-title" title={props.entry.path}>
              <span class="file-node-title-name-part">{name}</span>
              <span class="file-node-title-ext-part">{ext}</span>
            </span>
          }
        >
          <InlineRenameInput
            initialValue={props.entry.name}
            stemLength={name.length}
            onCommit={props.onCommitRename}
            onCancel={props.onCancelRename}
          />
        </Show>
      </div>
    </div>
  );
}

function InlineRenameInput(props: {
  initialValue: string;
  stemLength: number;
  onCommit(name: string): void;
  onCancel(): void;
}) {
  let inputRef!: HTMLInputElement;
  let settled = false;

  const commit = () => {
    if (settled) return;
    settled = true;
    props.onCommit(inputRef.value);
  };

  const cancel = () => {
    if (settled) return;
    settled = true;
    props.onCancel();
  };

  onMount(() => {
    requestAnimationFrame(() => {
      if (!inputRef) return;
      inputRef.focus();
      inputRef.setSelectionRange(0, props.stemLength);
    });
  });

  return (
    <input
      ref={inputRef}
      type="text"
      class="file-tree-rename-input"
      value={props.initialValue}
      spellcheck={false}
      onClick={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          e.preventDefault();
          commit();
        } else if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          cancel();
        }
      }}
      onBlur={() => commit()}
    />
  );
}

function DeleteConfirmDialog(props: {
  name: string;
  isDir: boolean;
  onConfirm(): void;
  onCancel(): void;
}) {
  let deleteBtn!: HTMLButtonElement;

  onMount(() => {
    requestAnimationFrame(() => deleteBtn?.focus());
  });

  return (
    <>
      <div class="modal-backdrop in" onMouseDown={() => props.onCancel()} />
      <div
        class="modal in"
        id="delete-confirm-dialog"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="delete-confirm-title"
        aria-describedby="delete-confirm-desc"
        style={{ display: "flex" }}
        onMouseDown={(e) => e.target === e.currentTarget && props.onCancel()}
      >
        <div class="modal-dialog">
          <div class="modal-content">
            <div class="modal-header">
              <div class="modal-title" id="delete-confirm-title">
                Delete {props.isDir ? "Folder" : "File"}
              </div>
            </div>
            <div class="modal-body" id="delete-confirm-desc">
              Are you sure you want to permanently delete "{props.name}"?
            </div>
            <div class="modal-footer">
              <button
                type="button"
                id="delete-cancel-btn"
                class="btn btn-default"
                onClick={() => props.onCancel()}
              >
                Cancel
              </button>
              <button
                ref={deleteBtn}
                type="button"
                id="delete-confirm-btn"
                class="btn btn-danger"
                onClick={() => props.onConfirm()}
              >
                Delete
              </button>
            </div>
          </div>
        </div>
      </div>
    </>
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
