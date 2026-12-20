// Main editor window entry point.
// Loads `jotter-md` WASM, mounts the Typora 1 single-pane chrome, attaches ProseMirror
// and CodeMirror 5 source mode, and wires native `menu:*` events and shortcuts.
//
// Adapted from Marpora (`web/src/main.tsx`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import "./styles/base.css";
import { Node as PMNode } from "prosemirror-model";
import { TextSelection } from "prosemirror-state";
import type { EditorView } from "prosemirror-view";
import { render } from "solid-js/web";
import type { CodeMirrorEditor } from "./cm";
import { App } from "./chrome/App";
import { createCloseHandlers } from "./chrome/CloseDialog";
import { Search, type SearchStatus, type SearchTarget } from "./chrome/search";
import { createSourceEditor, type SourceHandle } from "./chrome/source";
import { activeHeadingIndex, countDoc, countText, outlineEqual, outlineOf, setUi, ui } from "./chrome/store";
import { applyManifest } from "./chrome/theme";
import { insertTable } from "./editor/commands";
import { createDiagramPanel, refreshDiagrams } from "./editor/diagramview";
import { createEditor, type EditorHandle } from "./editor/editor";
import { MathBlockView, refreshMathBlocks } from "./editor/mathblock";
import { InlineMathView } from "./editor/mathinline";
import { registerNodeViewHooks } from "./editor/nodeviews";
import { schema } from "./editor/schema";
import {
  replaceAll as pmReplaceAll,
  replaceCurrent as pmReplaceCurrent,
  searchStatus as pmSearchStatus,
  setSearch as pmSetSearch,
  stepSearch as pmStepSearch,
} from "./editor/search";
import {
  activeThemeName,
  connect,
  type DocumentSnapshot,
  type ExportMenuPayload,
  report,
  resolveAssetUrl,
  type ThemeManifest,
  type ViewTogglePayload,
  type WindowFlags,
} from "./ipc";
import { type Flavor, getFlavor, initMd, parseMarkdown, type PMNodeJson, serializeDoc, setFlavor } from "./md";
import { getMathOptions, setMathOptions } from "./math";

function makePmSearchTarget(getEditor: () => EditorHandle | null): SearchTarget {
  const empty: SearchStatus = { count: 0, current: -1 };
  return {
    find(pattern) {
      const ed = getEditor();
      if (!ed) return empty;
      pmSetSearch(ed.view, pattern, ed.view.state.selection.from, true);
      return pmSearchStatus(ed.view.state);
    },
    step(dir) {
      const ed = getEditor();
      if (!ed) return empty;
      pmStepSearch(ed.view, dir);
      return pmSearchStatus(ed.view.state);
    },
    replace(text, regexp) {
      const ed = getEditor();
      if (!ed) return empty;
      pmReplaceCurrent(ed.view, text, regexp);
      return pmSearchStatus(ed.view.state);
    },
    replaceAll(text, regexp) {
      const ed = getEditor();
      if (!ed) return 0;
      return pmReplaceAll(ed.view, text, regexp);
    },
    status() {
      const ed = getEditor();
      return ed ? pmSearchStatus(ed.view.state) : empty;
    },
    selectedText() {
      const ed = getEditor();
      if (!ed) return "";
      const { from, to, empty: isEmpty } = ed.view.state.selection;
      return isEmpty ? "" : ed.view.state.doc.textBetween(from, to, "\n");
    },
    focus() {
      getEditor()?.view.focus();
    },
    undo() {
      getEditor()?.execCommand("undo");
    },
  };
}

function makeCmSearchTarget(getCm: () => CodeMirrorEditor | null): SearchTarget {
  let pattern: RegExp | null = null;
  let hits: { from: number; to: number }[] = [];
  let current = -1;
  let marks: { clear(): void }[] = [];

  const clearMarks = () => {
    for (const m of marks) m.clear();
    marks = [];
  };

  const paint = (cm: CodeMirrorEditor) => {
    clearMarks();
    hits.forEach((h, i) => {
      const from = cm.posFromIndex(h.from);
      const to = cm.posFromIndex(h.to);
      marks.push(
        cm.markText(from, to, {
          className: i === current ? "cm-search-hit md-search-select" : "cm-search-hit",
        }),
      );
    });
    if (current >= 0 && hits[current]) {
      const from = cm.posFromIndex(hits[current].from);
      const to = cm.posFromIndex(hits[current].to);
      cm.setSelection(from, to, { scroll: true });
    }
  };

  const computeHits = (cm: CodeMirrorEditor, p: RegExp | null) => {
    hits = [];
    if (!p) return;
    const text = cm.getValue();
    p.lastIndex = 0;
    for (let m = p.exec(text); m; m = p.exec(text)) {
      if (!m[0]) {
        p.lastIndex++;
        continue;
      }
      hits.push({ from: m.index, to: m.index + m[0].length });
      if (hits.length >= 5000) break;
    }
  };

  const expand = (text: string, p: RegExp, repl: string, regexp: boolean) =>
    regexp ? text.replace(new RegExp(p.source, p.flags.replace("g", "")), repl) : repl;

  return {
    find(nextPattern) {
      const cm = getCm();
      pattern = nextPattern;
      if (!cm || !pattern) {
        hits = [];
        current = -1;
        if (cm) clearMarks();
        return { count: 0, current: -1 };
      }
      computeHits(cm, pattern);
      const cursorIndex = cm.indexFromPos(cm.getCursor());
      current = hits.length ? Math.max(0, hits.findIndex((h) => h.from >= cursorIndex)) : -1;
      paint(cm);
      return { count: hits.length, current };
    },
    step(dir) {
      const cm = getCm();
      if (!cm || !hits.length) return { count: 0, current: -1 };
      current = (current + dir + hits.length) % hits.length;
      paint(cm);
      return { count: hits.length, current };
    },
    replace(text, regexp) {
      const cm = getCm();
      if (!cm || !pattern || current < 0 || !hits[current]) return { count: hits.length, current };
      const hit = hits[current];
      const matched = cm.getValue().slice(hit.from, hit.to);
      cm.replaceRange(expand(matched, pattern, text, regexp), cm.posFromIndex(hit.from), cm.posFromIndex(hit.to));
      computeHits(cm, pattern);
      current = hits.length ? Math.min(current, hits.length - 1) : -1;
      paint(cm);
      return { count: hits.length, current };
    },
    replaceAll(text, regexp) {
      const cm = getCm();
      if (!cm || !pattern || !hits.length) return 0;
      const total = hits.length;
      cm.operation(() => {
        for (let i = hits.length - 1; i >= 0; i--) {
          const hit = hits[i];
          const matched = cm.getValue().slice(hit.from, hit.to);
          cm.replaceRange(
            expand(matched, pattern!, text, regexp),
            cm.posFromIndex(hit.from),
            cm.posFromIndex(hit.to),
          );
        }
      });
      computeHits(cm, pattern);
      current = hits.length ? 0 : -1;
      paint(cm);
      return total;
    },
    status: () => ({ count: hits.length, current }),
    selectedText: () => getCm()?.getSelection() ?? "",
    focus: () => getCm()?.focus(),
    undo: () => getCm()?.undo(),
  };
}

const MENU_COMMANDS: Record<string, string> = {
  "menu:paragraph:paragraph": "paragraph",
  "menu:paragraph:code-fence": "code-fence",
  "menu:paragraph:math-block": "math-block",
  "menu:paragraph:quote": "quote",
  "menu:paragraph:ordered-list": "ordered-list",
  "menu:paragraph:bullet-list": "bullet-list",
  "menu:paragraph:task-list": "task-list",
  "menu:paragraph:hr": "hr",
  "menu:format:bold": "strong",
  "menu:format:italic": "em",
  "menu:format:underline": "underline",
  "menu:format:code": "code",
  "menu:format:strikethrough": "strike",
  "menu:format:highlight": "highlight",
  "menu:format:superscript": "sup",
  "menu:format:subscript": "sub",
  "menu:format:link": "link",
  "menu:format:image": "insert-image",
  "menu:format:inline-math": "inline-math",
  "menu:format:clear": "clear-format",
};

async function start() {
  const [backend] = await Promise.all([connect(), initMd()]);
  const [docSnapshot, settings] = await Promise.all([backend.initialDocument(), backend.getSettings()]);

  setFlavor(docSnapshot.flavor);
  setMathOptions({ autoNumber: settings.autoNumberMath });
  registerNodeViewHooks({
    math_inline: (node, view, getPos) => new InlineMathView(node, view, getPos),
    math_block: (node, view, getPos, decorations) =>
      new MathBlockView(node, view, getPos, decorations),
    diagram: createDiagramPanel,
  });
  let currentFlags: WindowFlags = { ...docSnapshot.flags };
  let globalShowStatusBar = settings.showStatusBar;
  let windowLabel = docSnapshot.label;
  let allowRemote = docSnapshot.allowRemote;
  document.body.dataset.allowRemote = String(allowRemote);

  const initialParsed = parseMarkdown(docSnapshot.source);
  const initialPmDoc = PMNode.fromJSON(schema, initialParsed.doc);

  let editor: EditorHandle | null = null;
  let source: SourceHandle | null = null;

  let chromeTimer: ReturnType<typeof setTimeout> | null = null;
  let lastSelectionEmpty = true;

  const updateChromeFromEditor = (view: EditorView) => {
    if (chromeTimer) {
      clearTimeout(chromeTimer);
      chromeTimer = null;
    }
    const { from, to, empty, head } = view.state.selection;
    lastSelectionEmpty = empty;
    const selection = empty ? "" : view.state.doc.textBetween(from, to, " ");
    const nextOutline = outlineOf(view.state.doc);
    const nextActive = activeHeadingIndex(nextOutline, head);
    const nextCounts = countDoc(view.state.doc, selection);
    if (!outlineEqual(ui.outline, nextOutline)) {
      setUi("outline", nextOutline);
    }
    if (ui.activeHeading !== nextActive) {
      setUi("activeHeading", nextActive);
    }
    if (
      ui.counts.words !== nextCounts.words ||
      ui.counts.chars !== nextCounts.chars ||
      ui.counts.lines !== nextCounts.lines ||
      ui.counts.selWords !== nextCounts.selWords ||
      ui.counts.selChars !== nextCounts.selChars
    ) {
      setUi("counts", nextCounts);
    }
  };

  const scheduleChromeFromEditor = (view: EditorView, docChanged: boolean) => {
    if (!docChanged) {
      const { from, to, empty, head } = view.state.selection;
      const nextActive = activeHeadingIndex(outlineOf(view.state.doc), head);
      if (ui.activeHeading !== nextActive) {
        setUi("activeHeading", nextActive);
      }
      if (!empty || !lastSelectionEmpty) {
        lastSelectionEmpty = empty;
        const selection = empty ? "" : view.state.doc.textBetween(from, to, " ");
        const nextCounts = countDoc(view.state.doc, selection);
        if (
          ui.counts.selWords !== nextCounts.selWords ||
          ui.counts.selChars !== nextCounts.selChars
        ) {
          setUi("counts", nextCounts);
        }
      }
      return;
    }
    if (chromeTimer) clearTimeout(chromeTimer);
    chromeTimer = setTimeout(() => {
      chromeTimer = null;
      if (!view.isDestroyed) updateChromeFromEditor(view);
    }, 120);
  };

  const applyFlagsToUiAndEditor = (flags: WindowFlags) => {
    const prevSource = currentFlags.sourceMode;
    currentFlags = { ...flags };
    setUi({
      sidebar: flags.sidebar,
      sourceMode: flags.sourceMode,
      focusMode: flags.focusMode,
      typewriterMode: flags.typewriterMode,
      showStatusBar: flags.showStatusBar && globalShowStatusBar,
    });
    editor?.toggleFocus(flags.focusMode);
    editor?.toggleTypewriter(flags.typewriterMode);
    editor?.setReadOnly(flags.readOnly);
    source?.setReadOnly(flags.readOnly);
    if (flags.sourceMode !== prevSource && source) {
      const action = flags.sourceMode ? source.enter() : source.exit();
      void action.then(
        () => search.retarget(),
        (err) => {
          report(err);
          currentFlags = { ...currentFlags, sourceMode: prevSource };
          setUi("sourceMode", prevSource);
        },
      );
    }
  };

  const persistFlags = (patch: Partial<WindowFlags>) => {
    const nextFlags: WindowFlags = { ...currentFlags, ...patch };
    applyFlagsToUiAndEditor(nextFlags);
    void backend.setWindowFlags(nextFlags).catch(report);
  };

  const search = new Search(() =>
    source?.active ? makeCmSearchTarget(() => source?.codeMirror ?? null) : makePmSearchTarget(() => editor),
  );

  setUi({
    path: docSnapshot.path,
    dirty: docSnapshot.dirty,
    sidebar: currentFlags.sidebar,
    sourceMode: currentFlags.sourceMode,
    focusMode: currentFlags.focusMode,
    typewriterMode: currentFlags.typewriterMode,
    showStatusBar: currentFlags.showStatusBar && settings.showStatusBar,
    outline: outlineOf(initialPmDoc),
    counts: countDoc(initialPmDoc),
  });

  const appliedTheme = await applyManifest(docSnapshot.theme);
  setUi("theme", appliedTheme || activeThemeName(settings));

  backend.onThemeChanged((manifest) => {
    void applyManifest(manifest).then((id) => {
      setUi("theme", id);
      refreshDiagrams();
    }, report);
  });

  backend.onSettingsChanged((next) => {
    const prevFlavor = getFlavor();
    const flavorChanged =
      prevFlavor.inlineMath !== next.flavor.inlineMath ||
      prevFlavor.highlight !== next.flavor.highlight ||
      prevFlavor.subscript !== next.flavor.subscript ||
      prevFlavor.superscript !== next.flavor.superscript;
    setFlavor(next.flavor);
    if (flavorChanged && editor && !source?.active) {
      const currentEditor = editor;
      const flush = currentEditor.sync?.flush() ?? Promise.resolve();
      void flush
        .then(() => backend.initialDocument())
        .then((snap) => {
          currentEditor.loadDoc(snap.source, snap.version);
          updateChromeFromEditor(currentEditor.view);
        }, report);
    }
    if (next.autoNumberMath !== getMathOptions().autoNumber) {
      setMathOptions({ autoNumber: next.autoNumberMath });
      refreshMathBlocks();
    }
    globalShowStatusBar = next.showStatusBar;
    allowRemote = next.allowRemote;
    document.body.dataset.allowRemote = String(allowRemote);
    setUi("showStatusBar", globalShowStatusBar && currentFlags.showStatusBar);
  });

  backend.onRemotePolicyChanged((nextAllowRemote) => {
    allowRemote = nextAllowRemote;
    document.body.dataset.allowRemote = String(allowRemote);
  });

  backend.onWindowFlagsChanged((flags) => {
    applyFlagsToUiAndEditor(flags);
  });

  const applyOpenedDocument = (nextDoc: DocumentSnapshot) => {
    windowLabel = nextDoc.label;
    allowRemote = nextDoc.allowRemote;
    document.body.dataset.allowRemote = String(allowRemote);
    setFlavor(nextDoc.flavor);
    editor?.loadDoc(nextDoc.source, nextDoc.version);
    if (source?.active) void source.reload().catch(report);
    setUi({
      path: nextDoc.path,
      dirty: nextDoc.dirty,
      docSeq: ui.docSeq + 1,
      counts: countText(nextDoc.source),
    });
    if (editor) updateChromeFromEditor(editor.view);
    applyFlagsToUiAndEditor(nextDoc.flags);
    void applyManifest(nextDoc.theme).then((id) => {
      setUi("theme", id);
      refreshDiagrams();
    }, report);
  };

  backend.onDocumentOpened(applyOpenedDocument);

  let saveInFlight: Promise<void> | null = null;
  const save = (saveAs: boolean): Promise<void> => {
    if (saveInFlight) return saveInFlight;
    saveInFlight = (async () => {
      if (source?.active) await source.flush();
      else await editor?.sync?.flush();
      const res =
        saveAs || !ui.path ? await backend.saveDocumentAs() : await backend.saveDocument();
      if (res) {
        setUi({ path: res.path, dirty: false });
      }
    })().finally(() => {
      saveInFlight = null;
    });
    return saveInFlight;
  };

  const closeHandlers = createCloseHandlers(
    backend,
    () => save(false),
    () => ui.dirty,
  );
  backend.onCloseRequested(() => closeHandlers.onCloseRequested());

  const resetToNewDocument = async () => {
    const flush = source?.active ? source.flush() : editor?.sync?.flush() ?? Promise.resolve();
    await flush;
    const nextDoc = await backend.newDocument();
    applyOpenedDocument(nextDoc);
  };

  const triggerNewDocument = () => {
    closeHandlers.requestNewDocument(resetToNewDocument);
  };

  backend.onMenuEvent((event, payload) => {
    if (event === "menu:file:new") {
      triggerNewDocument();
    } else if (event === "menu:file:open") {
      void backend
        .openFileDialog()
        .then((outcome) => {
          if (outcome?.action === "loaded" && outcome.document) {
            applyOpenedDocument(outcome.document);
          }
        }, report);
    } else if (event === "menu:file:open-folder") {
      void backend
        .openFolderDialog()
        .then((tree) => {
          if (tree) {
            setUi({ sidebar: true, sidebarTab: "files", libraryVersion: ui.libraryVersion + 1 });
            persistFlags({ sidebar: true });
          }
        }, report);
    } else if (event === "menu:file:save") {
      void save(false).catch(report);
    } else if (event === "menu:file:save-as") {
      void save(true).catch(report);
    } else if (event === "menu:file:reload") {
      void backend
        .reloadDocument()
        .then((res) => {
          editor?.loadDoc(res.source, res.version);
          if (source?.active) void source.reload().catch(report);
          setUi({ dirty: res.dirty, docSeq: ui.docSeq + 1 });
          if (editor) updateChromeFromEditor(editor.view);
        }, report);
    } else if (event === "menu:file:export" && payload && typeof payload === "object") {
      const { format, styled } = payload as ExportMenuPayload;
      const flush = source?.active ? source.flush() : editor?.sync?.flush() ?? Promise.resolve();
      void flush.then(() => backend.exportDocument(format, null, styled), report);
    } else if (event === "menu:edit:undo") {
      if (source?.active) source.execCommand("undo");
      else editor?.execCommand("undo");
    } else if (event === "menu:edit:redo") {
      if (source?.active) source.execCommand("redo");
      else editor?.execCommand("redo");
    } else if (event === "menu:edit:find") {
      search.open(false);
    } else if (event === "menu:edit:replace") {
      search.open(true);
    } else if (event === "menu:paragraph:table") {
      setUi("tableDialog", true);
    } else if (event === "menu:paragraph:heading" && typeof payload === "number") {
      editor?.execCommand(`heading-${payload}`);
    } else if (event in MENU_COMMANDS) {
      editor?.execCommand(MENU_COMMANDS[event]);
    } else if (event === "menu:view:toggle" && payload && typeof payload === "object") {
      const { flag, enabled } = payload as ViewTogglePayload;
      applyFlagsToUiAndEditor({ ...currentFlags, [flag]: enabled });
    }
  });

  const openInCurrentWindow = (path: string) => {
    if (ui.path && path === ui.path) return;
    closeHandlers.confirmIfDirty(async () => {
      const flush = source?.active ? source.flush() : editor?.sync?.flush() ?? Promise.resolve();
      await flush;
      const outcome = await backend.openPath(path, true);
      if (outcome?.action === "loaded" && outcome.document) {
        applyOpenedDocument(outcome.document);
      }
    });
  };

  // Global keyboard shortcuts matching Typora 1 & `src/menu.rs` (works in browser and Tauri;
  // capture phase ensures WebView2 / ProseMirror / CodeMirror cannot swallow Ctrl+S or Ctrl+N).
  window.addEventListener(
    "keydown",
    (e) => {
      const mod = e.ctrlKey || e.metaKey;
      const key = e.key.toLowerCase();
      if (mod && !e.shiftKey && key === "s") {
        e.preventDefault();
        void save(false).catch(report);
      } else if (mod && e.shiftKey && key === "s") {
        e.preventDefault();
        void save(true).catch(report);
      } else if (mod && !e.shiftKey && key === "n") {
        e.preventDefault();
        triggerNewDocument();
      } else if (mod && !e.shiftKey && key === "o") {
        e.preventDefault();
        void backend
          .openFileDialog()
          .then((outcome) => {
            if (outcome?.action === "loaded" && outcome.document) {
              applyOpenedDocument(outcome.document);
            }
          }, report);
      } else if (mod && e.key === "/") {
        e.preventDefault();
        persistFlags({ sourceMode: !currentFlags.sourceMode });
      } else if (mod && !e.shiftKey && key === "f") {
        e.preventDefault();
        search.open(false);
      } else if (mod && !e.shiftKey && key === "h") {
        e.preventDefault();
        search.open(true);
      } else if (mod && e.shiftKey && key === "l") {
        e.preventDefault();
        persistFlags({ sidebar: !ui.sidebar });
      } else if (mod && !e.shiftKey && key === "p") {
        e.preventDefault();
        setUi("quickOpen", !ui.quickOpen);
      } else if (e.key === "F8") {
        e.preventDefault();
        persistFlags({ focusMode: !currentFlags.focusMode });
      } else if (e.key === "F9") {
        e.preventDefault();
        persistFlags({ typewriterMode: !currentFlags.typewriterMode });
      }
    },
    true,
  );

  render(
    () => (
      <App
        backend={backend}
        onOutlineClick={(pos, index) => {
          if (!editor) return;
          const livePos =
            index !== undefined ? (outlineOf(editor.view.state.doc)[index]?.pos ?? pos) : pos;
          const target = Math.min(livePos + 1, editor.view.state.doc.content.size);
          editor.view.dispatch(
            editor.view.state.tr.setSelection(TextSelection.near(editor.view.state.doc.resolve(target))).scrollIntoView(),
          );
          editor.view.focus();
        }}
        onOpenFile={openInCurrentWindow}
        onOpenMatch={(path) => openInCurrentWindow(path)}
        onDocumentSync={(doc) => applyOpenedDocument(doc)}
        selectedText={() => {
          if (source?.active) return source.codeMirror?.getSelection() ?? "";
          if (!editor) return "";
          const { from, to, empty } = editor.view.state.selection;
          return empty ? "" : editor.view.state.doc.textBetween(from, to, " ");
        }}
        onToggleSidebar={() => persistFlags({ sidebar: !ui.sidebar })}
        onToggleSource={() => persistFlags({ sourceMode: !currentFlags.sourceMode })}
        mountEditor={(el) => {
          editor = createEditor(el, {
            doc: initialPmDoc,
            version: docSnapshot.version,
            backend,
            focusMode: currentFlags.focusMode,
            typewriterMode: currentFlags.typewriterMode,
            readOnly: currentFlags.readOnly,
            assetUrl: (src) => resolveAssetUrl(src, windowLabel),
            onChange: (view, tr) => {
              scheduleChromeFromEditor(view, tr.docChanged);
              if (tr.docChanged) search.refresh();
            },
            onDirtyChange: (dirty) => setUi("dirty", dirty),
            onModeChange: async (mode) => {
              persistFlags({ sourceMode: mode === "source" });
            },
          });
          updateChromeFromEditor(editor.view);
        }}
        mountSource={(el) => {
          source = createSourceEditor(el, {
            backend,
            getSync: () => editor?.sync ?? null,
            getView: () => editor?.view ?? null,
            loadDoc: (src, ver) => {
              editor?.loadDoc(src, ver);
              if (editor) updateChromeFromEditor(editor.view);
            },
            onChange: (text) => setUi("counts", countText(text)),
            onDirtyChange: (dirty) => setUi("dirty", dirty),
          });
          if (currentFlags.readOnly) source.setReadOnly(true);
          if (currentFlags.sourceMode) {
            void source.enter().catch(report);
          }
        }}
        search={search}
        onInsertTable={(cols, rows) => {
          if (!editor) return;
          insertTable(cols, Math.max(1, rows - 1))(editor.view.state, editor.view.dispatch, editor.view);
          editor.view.focus();
        }}
        onCloseSave={() => closeHandlers.handleSave()}
        onCloseDiscard={() => closeHandlers.handleDiscard()}
        onCloseCancel={() => closeHandlers.handleCancel()}
      />
    ),
    document.body,
  );

  if (import.meta.env.DEV) {
    (window as unknown as Record<string, unknown>).__jotter = {
      getCanonicalSource: async () => {
        if (source?.active) await source.flush();
        else await editor?.sync?.flush();
        return (await backend.initialDocument()).source;
      },
      getMarkdown: () => (editor ? serializeDoc(editor.view.state.doc.toJSON() as PMNodeJson) : ""),
      setReadOnly: (on: boolean) => persistFlags({ readOnly: on }),
      setFlavor: (f: Partial<Flavor>) => setFlavor(f),
      applyThemeManifest: async (manifest: ThemeManifest) => {
        const id = await applyManifest(manifest);
        setUi("theme", id);
        refreshDiagrams();
        return id;
      },
      execCommand: (id: string) => editor?.execCommand(id) ?? false,
      getSelection: () => {
        if (!editor) return { from: 0, to: 0, head: 0, text: "" };
        const { from, to, head } = editor.view.state.selection;
        return { from, to, head, text: editor.view.state.doc.textBetween(from, to) };
      },
    };
  }
}

void start().catch(report);
