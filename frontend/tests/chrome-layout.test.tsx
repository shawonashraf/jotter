import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { App } from "../src/chrome/App";
import { Search } from "../src/chrome/search";
import { createMemoryBackend } from "../src/ipc";

describe("Typora 1 single-pane chrome", () => {
  let dispose: (() => void) | null = null;

  afterEach(() => {
    dispose?.();
    dispose = null;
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
});
