import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { App } from "../src/chrome/App";
import { createCloseHandlers } from "../src/chrome/CloseDialog";
import { Search } from "../src/chrome/search";
import { setUi, ui } from "../src/chrome/store";
import { createMemoryBackend, DEFAULT_SETTINGS, resolveAssetUrl } from "../src/ipc";

describe("Typora 1 single-pane chrome", () => {
  let dispose: (() => void) | null = null;

  afterEach(() => {
    dispose?.();
    dispose = null;
    setUi({ closeDialog: false, dirty: false, path: null });
    document.body.innerHTML = "";
    document.body.className = "";
  });

  it("renders_typora1_single_pane_chrome_without_toolbar_or_preview_iframe", () => {
    const backend = createMemoryBackend("");
    const search = new Search(() => ({
      find: () => ({ count: 0, current: -1 }),
      step: () => ({ count: 0, current: -1 }),
      replace: () => ({ count: 0, current: -1 }),
      replaceAll: () => 0,
      status: () => ({ count: 0, current: -1 }),
      selectedText: () => "",
      focus: () => {},
      undo: () => {},
    }));

    const onToggleSidebar = vi.fn();
    const root = document.createElement("div");
    document.body.append(root);

    dispose = render(
      () => (
        <App
          backend={backend}
          onOutlineClick={vi.fn()}
          onOpenFile={vi.fn()}
          onOpenMatch={vi.fn()}
          selectedText={() => ""}
          onToggleSidebar={onToggleSidebar}
          onToggleSource={vi.fn()}
          mountEditor={vi.fn()}
          mountSource={vi.fn()}
          search={search}
          onInsertTable={vi.fn()}
        />
      ),
      root,
    );

    expect(document.querySelector("#toolbar")).toBeNull();
    expect(document.querySelector("iframe#preview")).toBeNull();

    const sidebar = document.querySelector("#typora-sidebar");
    expect(sidebar).not.toBeNull();
    const filesTab = sidebar!.querySelector(".info-panel-tab-wrapper > .info-panel-tab#info-panel-tab-file");
    const outlineTab = sidebar!.querySelector(".info-panel-tab-wrapper > .info-panel-tab#info-panel-tab-outline");
    expect(filesTab?.textContent?.trim()).toBe("Files");
    expect(outlineTab?.textContent?.trim()).toBe("Outline");
    expect(sidebar!.querySelector("#typora-sidebar-resizer")).not.toBeNull();
    expect(sidebar!.querySelector("#file-library-search")).toBeNull();
    expect(sidebar!.querySelector(".file-library-empty")?.textContent?.trim()).toBe("No Folder is Opened.");
    expect(sidebar!.querySelector("#sidebar-footer-main-item-label")?.textContent?.trim()).toBe("Open Folder...");
    expect(sidebar!.querySelector("#sidebar-files-menu-btn svg")).not.toBeNull();

    const content = document.querySelector("content");
    expect(content).not.toBeNull();
    expect(content!.querySelector("#write")).not.toBeNull();
    expect(content!.querySelector("#typora-source")).not.toBeNull();

    const footer = document.querySelector("footer.ty-footer");
    expect(footer).not.toBeNull();
    const sidebarBtn = footer!.querySelector<HTMLButtonElement>("#outline-btn");
    expect(sidebarBtn?.querySelector("svg")).not.toBeNull();
    sidebarBtn!.click();
    expect(onToggleSidebar).toHaveBeenCalledTimes(1);
    expect(footer!.querySelector("#toggle-sourceview-btn svg")).not.toBeNull();
    expect(footer!.querySelector("#footer-word-count")?.textContent?.trim()).toBe("0 Words");
  });

  it("renders_file_tree_backgrounds_dir_collapse_and_sidebar_footer_menu", async () => {
    const backend = createMemoryBackend("");
    vi.spyOn(backend, "listFiles").mockResolvedValue({
      root: "/notes",
      truncated: false,
      entries: [
        { name: "sub", path: "/notes/sub", relativePath: "sub", isDir: true, depth: 0 },
        { name: "child.md", path: "/notes/sub/child.md", relativePath: "sub/child.md", isDir: false, depth: 1 },
        { name: "alpha.md", path: "/notes/alpha.md", relativePath: "alpha.md", isDir: false, depth: 0 },
      ],
    });
    const search = new Search(() => ({
      find: () => ({ count: 0, current: -1 }),
      step: () => ({ count: 0, current: -1 }),
      replace: () => ({ count: 0, current: -1 }),
      replaceAll: () => 0,
      status: () => ({ count: 0, current: -1 }),
      selectedText: () => "",
      focus: () => {},
      undo: () => {},
    }));

    setUi({ sidebar: true, sidebarTab: "files", path: "/notes/alpha.md" });
    const root = document.createElement("div");
    document.body.append(root);

    dispose = render(
      () => (
        <App
          backend={backend}
          onOutlineClick={vi.fn()}
          onOpenFile={vi.fn()}
          onOpenMatch={vi.fn()}
          selectedText={() => ""}
          onToggleSidebar={vi.fn()}
          onToggleSource={vi.fn()}
          mountEditor={vi.fn()}
          mountSource={vi.fn()}
          search={search}
          onInsertTable={vi.fn()}
        />
      ),
      root,
    );

    await Promise.resolve();
    await Promise.resolve();

    const activeRow = document.querySelector<HTMLElement>('.file-tree-node[data-path="/notes/alpha.md"]');
    expect(activeRow?.classList.contains("active")).toBe(true);
    expect(activeRow?.classList.contains("file-library-file-node")).toBe(true);
    expect(activeRow?.querySelector(".file-node-background")).not.toBeNull();

    // Clicking a directory collapses and re-expands its descendants.
    const dirRow = document.querySelector<HTMLElement>('.file-tree-node[data-path="/notes/sub"]');
    expect(dirRow?.querySelector(".file-node-open-state")).not.toBeNull();
    expect(document.querySelector('.file-tree-node[data-path="/notes/sub/child.md"]')).not.toBeNull();
    dirRow!.click();
    expect(document.querySelector('.file-tree-node[data-path="/notes/sub/child.md"]')).toBeNull();
    dirRow!.click();
    expect(document.querySelector('.file-tree-node[data-path="/notes/sub/child.md"]')).not.toBeNull();

    // Sidebar footer menu opens on `⋮` button click.
    expect(document.querySelector("#sidebar-files-menu")).toBeNull();
    document.querySelector<HTMLButtonElement>("#sidebar-files-menu-btn")!.click();
    expect(document.querySelector("#sidebar-files-menu")).not.toBeNull();
    expect(document.querySelectorAll("#sidebar-files-menu .ty-side-sort-btn")).toHaveLength(2);
  });

  it("supports_right_click_context_menu_for_file_creation_rename_and_deletion", async () => {
    const backend = createMemoryBackend("# Hello\n");
    backend.files = {
      root: "/notes",
      truncated: false,
      entries: [
        { name: "alpha.md", path: "/notes/alpha.md", relativePath: "alpha.md", isDir: false, depth: 0 },
      ],
    };
    await backend.openPath("/notes/alpha.md", true);

    const onOpenFile = vi.fn();
    const onDocumentSync = vi.fn();
    const createFileSpy = vi.spyOn(backend, "createFile");
    const renameSpy = vi.spyOn(backend, "renameEntry");
    const deleteSpy = vi.spyOn(backend, "deleteEntry");

    const search = new Search(() => ({
      find: () => ({ count: 0, current: -1 }),
      step: () => ({ count: 0, current: -1 }),
      replace: () => ({ count: 0, current: -1 }),
      replaceAll: () => 0,
      status: () => ({ count: 0, current: -1 }),
      selectedText: () => "",
      focus: () => {},
      undo: () => {},
    }));

    setUi({ sidebar: true, sidebarTab: "files", path: "/notes/alpha.md" });
    const root = document.createElement("div");
    document.body.append(root);

    dispose = render(
      () => (
        <App
          backend={backend}
          onOutlineClick={vi.fn()}
          onOpenFile={onOpenFile}
          onOpenMatch={vi.fn()}
          onDocumentSync={onDocumentSync}
          selectedText={() => ""}
          onToggleSidebar={vi.fn()}
          onToggleSource={vi.fn()}
          mountEditor={vi.fn()}
          mountSource={vi.fn()}
          search={search}
          onInsertTable={vi.fn()}
        />
      ),
      root,
    );

    const flush = async () => {
      await Promise.resolve();
      await Promise.resolve();
      await Promise.resolve();
    };
    await flush();

    // Right-clicking root node shows New File & New Folder, without Rename/Delete.
    const rootRow = document.querySelector<HTMLElement>('.file-node-root[data-path="/notes"]')!;
    rootRow.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 50, clientY: 80 }));
    const ctxMenu = document.querySelector("#file-library-context-menu");
    expect(ctxMenu).not.toBeNull();
    expect(document.querySelector("#typora-sidebar")?.contains(ctxMenu)).toBe(false);
    expect(ctxMenu!.querySelector("#ctx-new-file")).not.toBeNull();
    expect(ctxMenu!.querySelector("#ctx-new-folder")).not.toBeNull();
    expect(ctxMenu!.querySelector("#ctx-rename")).toBeNull();
    expect(ctxMenu!.querySelector("#ctx-delete")).toBeNull();

    // New File creates a file and opens it.
    ctxMenu!.querySelector<HTMLButtonElement>("#ctx-new-file")!.click();
    const createInput = document.querySelector<HTMLInputElement>(".ty-inline-create-row .file-tree-rename-input")!;
    expect(createInput).not.toBeNull();
    createInput.value = "beta";
    createInput.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    await flush();
    expect(createFileSpy).toHaveBeenCalledWith("/notes", "beta");
    expect(onOpenFile).toHaveBeenCalledWith("/notes/beta.md");

    // Right-clicking a file shows Rename and Delete.
    const alphaRow = document.querySelector<HTMLElement>('.file-tree-node[data-path="/notes/alpha.md"]')!;
    alphaRow.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 50, clientY: 120 }));
    const fileCtx = document.querySelector("#file-library-context-menu")!;
    expect(fileCtx.querySelector("#ctx-rename")).not.toBeNull();
    expect(fileCtx.querySelector("#ctx-delete")).not.toBeNull();

    // Rename commits via Enter and syncs active document path.
    fileCtx.querySelector<HTMLButtonElement>("#ctx-rename")!.click();
    const renameInput = document.querySelector<HTMLInputElement>('.file-tree-node[data-path="/notes/alpha.md"] .file-tree-rename-input')!;
    expect(renameInput).not.toBeNull();
    renameInput.value = "alpha-renamed.md";
    renameInput.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    await flush();
    expect(renameSpy).toHaveBeenCalledWith("/notes/alpha.md", "alpha-renamed.md");
    expect(onDocumentSync).toHaveBeenCalledWith(expect.objectContaining({ path: "/notes/alpha-renamed.md" }));

    // Delete prompts confirmation dialog, then deletes and resets open document.
    const renamedRow = document.querySelector<HTMLElement>('.file-tree-node[data-path="/notes/alpha-renamed.md"]')!;
    renamedRow.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 50, clientY: 120 }));
    document.querySelector<HTMLButtonElement>("#ctx-delete")!.click();
    expect(document.querySelector("#delete-confirm-dialog")).not.toBeNull();
    document.querySelector<HTMLButtonElement>("#delete-confirm-btn")!.click();
    await flush();
    expect(deleteSpy).toHaveBeenCalledWith("/notes/alpha-renamed.md");
    expect(onDocumentSync).toHaveBeenCalledWith(expect.objectContaining({ path: null, source: "" }));
  });

  it("handles_in_place_new_document_for_clean_and_dirty_windows_without_closing", async () => {
    const backend = createMemoryBackend("draft");
    const confirmClose = vi.spyOn(backend, "confirmClose");
    const onNew = vi.fn(async () => {
      setUi({ dirty: false, path: null });
    });
    const handlers = createCloseHandlers(
      backend,
      async () => {
        setUi("dirty", false);
      },
      () => ui.dirty,
    );

    // Clean window: runs immediately with no prompt.
    setUi({ dirty: false, path: "/notes/a.md" });
    handlers.requestNewDocument(onNew);
    await Promise.resolve();
    expect(onNew).toHaveBeenCalledTimes(1);
    expect(ui.closeDialog).toBe(false);

    // Dirty window: opens confirmation dialog; Don't Save runs action without closing window.
    setUi({ dirty: true, path: "/notes/a.md" });
    handlers.confirmIfDirty(onNew);
    expect(ui.closeDialog).toBe(true);
    await handlers.handleDiscard();
    expect(onNew).toHaveBeenCalledTimes(2);
    expect(confirmClose).not.toHaveBeenCalled();
    expect(ui.closeDialog).toBe(false);

    // Dirty window + Save: saves first and proceeds in-window without closing.
    setUi({ dirty: true, path: "/notes/a.md" });
    handlers.confirmIfDirty(onNew);
    expect(ui.closeDialog).toBe(true);
    await handlers.handleSave();
    expect(onNew).toHaveBeenCalledTimes(3);
    expect(confirmClose).not.toHaveBeenCalled();
    expect(ui.closeDialog).toBe(false);
  });

  it("handles close-requested Save, Don't Save, Cancel, Escape, and failed save flows", async () => {
    const backend = createMemoryBackend("draft");
    const confirmClose = vi.spyOn(backend, "confirmClose");
    const cancelClose = vi.spyOn(backend, "cancelClose");
    const search = new Search(() => ({
      find: () => ({ count: 0, current: -1 }),
      step: () => ({ count: 0, current: -1 }),
      replace: () => ({ count: 0, current: -1 }),
      replaceAll: () => 0,
      status: () => ({ count: 0, current: -1 }),
      selectedText: () => "",
      focus: () => {},
      undo: () => {},
    }));

    let saveImpl = async () => {
      setUi("dirty", false);
    };
    const saveSpy = vi.fn(() => saveImpl());
    const handlers = createCloseHandlers(
      backend,
      saveSpy,
      () => ui.dirty,
    );

    const root = document.createElement("div");
    document.body.append(root);
    dispose = render(
      () => (
        <App
          backend={backend}
          onOutlineClick={vi.fn()}
          onOpenFile={vi.fn()}
          onOpenMatch={vi.fn()}
          selectedText={() => ""}
          onToggleSidebar={vi.fn()}
          onToggleSource={vi.fn()}
          mountEditor={vi.fn()}
          mountSource={vi.fn()}
          search={search}
          onInsertTable={vi.fn()}
          onCloseSave={() => handlers.handleSave()}
          onCloseDiscard={() => handlers.handleDiscard()}
          onCloseCancel={() => handlers.handleCancel()}
        />
      ),
      root,
    );

    const flush = async () => {
      await Promise.resolve();
      await Promise.resolve();
      await Promise.resolve();
    };

    // 1. Save succeeds cleanly -> confirms close.
    setUi({ dirty: true, path: "note.md" });
    handlers.onCloseRequested();
    handlers.onCloseRequested(); // re-entrancy guard: still a single dialog
    expect(document.querySelectorAll("#close-confirm-dialog")).toHaveLength(1);
    document.querySelector<HTMLButtonElement>("#close-save-btn")!.click();
    await flush();
    expect(saveSpy).toHaveBeenCalledTimes(1);
    expect(confirmClose).toHaveBeenCalledTimes(1);
    expect(cancelClose).toHaveBeenCalledTimes(0);
    expect(ui.closeDialog).toBe(false);

    // 2. Save cancelled or leaves dirty -> cancels close.
    saveImpl = async () => {
      // Simulate cancelled Save As dialog (dirty stays true).
    };
    setUi("dirty", true);
    handlers.onCloseRequested();
    document.querySelector<HTMLButtonElement>("#close-save-btn")!.click();
    await flush();
    expect(saveSpy).toHaveBeenCalledTimes(2);
    expect(confirmClose).toHaveBeenCalledTimes(1);
    expect(cancelClose).toHaveBeenCalledTimes(1);
    expect(ui.closeDialog).toBe(false);

    // 3. Don't Save -> confirms close without saving.
    setUi("dirty", true);
    handlers.onCloseRequested();
    document.querySelector<HTMLButtonElement>("#close-discard-btn")!.click();
    await flush();
    expect(saveSpy).toHaveBeenCalledTimes(2);
    expect(confirmClose).toHaveBeenCalledTimes(2);
    expect(ui.closeDialog).toBe(false);

    // 4. Cancel button -> cancels close.
    setUi("dirty", true);
    handlers.onCloseRequested();
    document.querySelector<HTMLButtonElement>("#close-cancel-btn")!.click();
    await flush();
    expect(cancelClose).toHaveBeenCalledTimes(2);
    expect(ui.closeDialog).toBe(false);

    // 5. Escape key -> cancels close.
    setUi("dirty", true);
    handlers.onCloseRequested();
    expect(document.querySelector("#close-confirm-dialog")).not.toBeNull();
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    await flush();
    expect(cancelClose).toHaveBeenCalledTimes(3);
    expect(ui.closeDialog).toBe(false);
  });

  it("resolves local asset URLs to window-scoped jotter-asset protocol in Tauri only", () => {
    expect(resolveAssetUrl("images/my photo.png", "doc-2", true)).toBe(
      "http://jotter-asset.localhost/doc-2/images/my%20photo.png",
    );
    expect(resolveAssetUrl("./a/b.png?v=1", "main", true)).toBe(
      "http://jotter-asset.localhost/main/a/b.png?v=1",
    );
    expect(resolveAssetUrl("images/pic.png", "main", false)).toBe("images/pic.png");

    for (const untouched of [
      "data:image/png;base64,AAAA",
      "blob:http://localhost/123",
      "http://example.com/a.png",
      "https://example.com/a.png",
      "//cdn.example.com/a.png",
      "#section-1",
    ]) {
      expect(resolveAssetUrl(untouched, "main", true)).toBe(untouched);
    }
  });

  it("enables remote resources by default while keeping YAML export settings disabled", () => {
    expect(DEFAULT_SETTINGS.allowRemote).toBe(true);
    expect(DEFAULT_SETTINGS.allowYamlExportSettings).toBe(false);
  });
});
