// Main editor window entry point.
// Mounts the Typora 1 single-pane chrome and loads the active theme cascade.
// Task 7 attaches ProseMirror & CodeMirror 5 inside `mountEditor` / `mountSource`.

import "./styles/base.css";
import { render } from "solid-js/web";
import { App } from "./chrome/App";
import { Search } from "./chrome/search";
import { countText, setUi, ui } from "./chrome/store";
import { applyManifest } from "./chrome/theme";
import { activeThemeName, connect, report, type ViewTogglePayload, type WindowFlags } from "./ipc";

async function start() {
  const backend = await connect();
  const [doc, settings] = await Promise.all([backend.initialDocument(), backend.getSettings()]);
  let currentFlags: WindowFlags = { ...doc.flags };

  setUi({
    path: doc.path,
    dirty: doc.dirty,
    sidebar: currentFlags.sidebar,
    sourceMode: currentFlags.sourceMode,
    focusMode: currentFlags.focusMode,
    typewriterMode: currentFlags.typewriterMode,
    showStatusBar: currentFlags.showStatusBar && settings.showStatusBar,
    counts: countText(doc.source),
  });

  const appliedTheme = await applyManifest(doc.theme);
  setUi("theme", appliedTheme || activeThemeName(settings));

  backend.onThemeChanged((manifest) => {
    void applyManifest(manifest).then((id) => setUi("theme", id), report);
  });

  backend.onSettingsChanged((next) => {
    setUi("showStatusBar", next.showStatusBar);
  });

  backend.onWindowFlagsChanged((flags) => {
    currentFlags = { ...flags };
    setUi({
      sidebar: flags.sidebar,
      sourceMode: flags.sourceMode,
      focusMode: flags.focusMode,
      typewriterMode: flags.typewriterMode,
      showStatusBar: flags.showStatusBar,
    });
  });

  backend.onDocumentOpened((nextDoc) => {
    currentFlags = { ...nextDoc.flags };
    setUi({
      path: nextDoc.path,
      dirty: nextDoc.dirty,
      counts: countText(nextDoc.source),
      sidebar: currentFlags.sidebar,
      sourceMode: currentFlags.sourceMode,
      focusMode: currentFlags.focusMode,
      typewriterMode: currentFlags.typewriterMode,
      showStatusBar: currentFlags.showStatusBar,
    });
    void applyManifest(nextDoc.theme).then((id) => setUi("theme", id), report);
  });

  backend.onMenuEvent((event, payload) => {
    if (event === "menu:edit:find") search.open(false);
    else if (event === "menu:edit:replace") search.open(true);
    else if (event === "menu:paragraph:table") setUi("tableDialog", true);
    else if (event === "menu:view:toggle" && payload && typeof payload === "object") {
      const { flag, enabled } = payload as ViewTogglePayload;
      currentFlags = { ...currentFlags, [flag]: enabled };
      if (flag === "sidebar") setUi("sidebar", enabled);
      else if (flag === "sourceMode") setUi("sourceMode", enabled);
      else if (flag === "focusMode") setUi("focusMode", enabled);
      else if (flag === "typewriterMode") setUi("typewriterMode", enabled);
      else if (flag === "showStatusBar") setUi("showStatusBar", enabled);
    }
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

  render(
    () => (
      <App
        backend={backend}
        onOutlineClick={() => {}}
        onOpenFile={(path) => {
          void backend.openPath(path).catch(report);
        }}
        onOpenMatch={(path) => {
          void backend.openPath(path).catch(report);
        }}
        selectedText={() => ""}
        onToggleSidebar={() => {
          const nextFlags: WindowFlags = { ...currentFlags, sidebar: !ui.sidebar };
          currentFlags = nextFlags;
          setUi("sidebar", nextFlags.sidebar);
          void backend.setWindowFlags(nextFlags).catch(report);
        }}
        onToggleSource={() => {
          const nextFlags: WindowFlags = { ...currentFlags, sourceMode: !ui.sourceMode };
          currentFlags = nextFlags;
          setUi("sourceMode", nextFlags.sourceMode);
          void backend.setWindowFlags(nextFlags).catch(report);
        }}
        mountEditor={(el) => {
          el.dataset.editorPlaceholder = "ready";
        }}
        mountSource={(el) => {
          el.dataset.sourcePlaceholder = "ready";
        }}
        search={search}
        onInsertTable={() => {}}
      />
    ),
    document.body,
  );
}

void start().catch(report);
