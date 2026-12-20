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
    const filesTab = sidebar!.querySelector("#sidepanel-segmented-input-files");
    const outlineTab = sidebar!.querySelector("#sidepanel-segmented-input-outline");
    expect(filesTab?.textContent?.trim()).toBe("Files");
    expect(outlineTab?.textContent?.trim()).toBe("Outline");
    expect(sidebar!.querySelector("#file-library-search")).toBeNull();
    expect(sidebar!.querySelector(".file-library-empty")?.textContent?.trim()).toBe("No Folder is Opened.");
    expect(sidebar!.querySelector("#sidebar-footer-main-item-label")?.textContent?.trim()).toBe("Open Folder...");

    const content = document.querySelector("content");
    expect(content).not.toBeNull();
    expect(content!.querySelector("#write")).not.toBeNull();
    expect(content!.querySelector("#typora-source")).not.toBeNull();

    const footer = document.querySelector("footer.ty-footer");
    expect(footer).not.toBeNull();
    const sidebarBtn = footer!.querySelector<HTMLButtonElement>("#sidebar-btn");
    expect(sidebarBtn?.textContent?.trim()).toBe("<");
    sidebarBtn!.click();
    expect(onToggleSidebar).toHaveBeenCalledTimes(1);
    expect(footer!.querySelector("#toggle-sourceview-btn")?.textContent?.trim()).toBe("</>");
    expect(footer!.querySelector("#footer-word-count")?.textContent?.trim()).toBe("0 Words");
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
