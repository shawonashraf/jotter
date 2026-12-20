// Tauri 2 IPC implementation matching `src/commands.rs`, `src/menu.rs`, and `src/windows.rs`.
// Wires the global `securitypolicyviolation` listener to `report_blocked_resource`.
//
// Adapted from Marpora (`web/src/ipc-tauri.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import type {
  AppInfo,
  Backend,
  BlockedResourceEntry,
  DeleteOutcome,
  DocumentSnapshot,
  ExportFormat,
  ExportResponse,
  ExternalChangeStatus,
  FileTree,
  OpenedDoc,
  OpenOutcome,
  Patch,
  PatchResponse,
  ReloadResponse,
  RemotePatch,
  RenameOutcome,
  RenderPayload,
  SaveResponse,
  Settings,
  ThemeInfo,
  ThemeManifest,
  WindowFlags,
} from "./ipc";

const MENU_EVENTS = [
  "menu:file:new",
  "menu:file:open",
  "menu:file:open-folder",
  "menu:file:save",
  "menu:file:save-as",
  "menu:file:reload",
  "menu:file:export",
  "menu:edit:undo",
  "menu:edit:redo",
  "menu:edit:find",
  "menu:edit:replace",
  "menu:paragraph:heading",
  "menu:paragraph:paragraph",
  "menu:paragraph:table",
  "menu:paragraph:code-fence",
  "menu:paragraph:math-block",
  "menu:paragraph:quote",
  "menu:paragraph:ordered-list",
  "menu:paragraph:bullet-list",
  "menu:paragraph:task-list",
  "menu:paragraph:hr",
  "menu:format:bold",
  "menu:format:italic",
  "menu:format:underline",
  "menu:format:code",
  "menu:format:strikethrough",
  "menu:format:highlight",
  "menu:format:superscript",
  "menu:format:subscript",
  "menu:format:link",
  "menu:format:image",
  "menu:format:inline-math",
  "menu:format:clear",
  "menu:view:toggle",
] as const;

let cspListenerInstalled = false;

function installCspViolationListener(): void {
  if (cspListenerInstalled || typeof window === "undefined") return;
  cspListenerInstalled = true;
  window.addEventListener("securitypolicyviolation", (event) => {
    const url = event.blockedURI || "";
    const directive = event.violatedDirective || event.effectiveDirective || "";
    if (!url && !directive) return;
    void invoke<void>("report_blocked_resource", { url, directive }).catch(() => {
      // Best-effort security telemetry; never interrupt editing.
    });
  });
}

export class TauriBackend implements Backend {
  constructor() {
    installCspViolationListener();
  }

  appInfo(): Promise<AppInfo> {
    return invoke<AppInfo>("app_info");
  }

  initialDocument(): Promise<OpenedDoc> {
    return invoke<OpenedDoc>("initial_document");
  }

  applyPatch(patch: Patch): Promise<PatchResponse> {
    return invoke<PatchResponse>("apply_patch", { patch });
  }

  replaceSource(source: string): Promise<RemotePatch> {
    return invoke<RemotePatch>("replace_source", { source });
  }

  newDocument(): Promise<DocumentSnapshot> {
    return invoke<DocumentSnapshot>("new_document");
  }

  openFileDialog(): Promise<OpenOutcome | null> {
    return invoke<OpenOutcome | null>("open_file_dialog");
  }

  openPath(path: string, inCurrentWindow = false): Promise<OpenOutcome> {
    return invoke<OpenOutcome>("open_path", { path, inCurrentWindow });
  }

  openFolderDialog(): Promise<FileTree | null> {
    return invoke<FileTree | null>("open_folder_dialog");
  }

  listFiles(): Promise<FileTree | null> {
    return invoke<FileTree | null>("list_files");
  }

  recentFiles(): Promise<string[]> {
    return invoke<string[]>("recent_files");
  }

  createFile(parentDir: string | null, name: string): Promise<string> {
    return invoke<string>("create_file", { parentDir, name });
  }

  createFolder(parentDir: string | null, name: string): Promise<string> {
    return invoke<string>("create_folder", { parentDir, name });
  }

  renameEntry(path: string, newName: string): Promise<RenameOutcome> {
    return invoke<RenameOutcome>("rename_entry", { path, newName });
  }

  deleteEntry(path: string): Promise<DeleteOutcome> {
    return invoke<DeleteOutcome>("delete_entry", { path });
  }

  saveDocument(): Promise<SaveResponse> {
    return invoke<SaveResponse>("save_document");
  }

  saveDocumentAs(path?: string | null): Promise<SaveResponse | null> {
    return invoke<SaveResponse | null>("save_document_as", { path: path ?? null });
  }

  reloadDocument(): Promise<ReloadResponse> {
    return invoke<ReloadResponse>("reload_document");
  }

  checkExternalChange(): Promise<ExternalChangeStatus> {
    return invoke<ExternalChangeStatus>("check_external_change");
  }

  listThemes(): Promise<ThemeInfo[]> {
    return invoke<ThemeInfo[]>("list_themes");
  }

  themeManifest(name?: string | null): Promise<ThemeManifest> {
    return invoke<ThemeManifest>("theme_manifest", { name: name ?? null });
  }

  getSettings(): Promise<Settings> {
    return invoke<Settings>("get_settings");
  }

  updateSettings(settings: Settings): Promise<Settings> {
    return invoke<Settings>("update_settings", { settings });
  }

  reportBlockedResource(url: string, directive: string): Promise<void> {
    return invoke<void>("report_blocked_resource", { url, directive });
  }

  blockedResources(): Promise<BlockedResourceEntry[]> {
    return invoke<BlockedResourceEntry[]>("blocked_resources");
  }

  exportDocument(
    format: ExportFormat,
    destination?: string | null,
    styled?: boolean | null,
  ): Promise<ExportResponse | null> {
    return invoke<ExportResponse | null>("export_document", {
      format,
      destination: destination ?? null,
      styled: styled ?? null,
    });
  }

  exportRenderComplete(requestId: string, payload: RenderPayload): Promise<void> {
    return invoke<void>("export_render_complete", { requestId, payload });
  }

  setWindowFlags(flags: WindowFlags): Promise<WindowFlags> {
    return invoke<WindowFlags>("set_window_flags", { flags });
  }

  cancelClose(): Promise<void> {
    return invoke<void>("cancel_close");
  }

  confirmClose(): Promise<void> {
    return invoke<void>("confirm_close");
  }

  openPreferences(): Promise<void> {
    return invoke<void>("open_preferences");
  }

  openAbout(): Promise<void> {
    return invoke<void>("open_about");
  }

  newWindow(): Promise<string> {
    return invoke<string>("new_window");
  }

  pickFolder(_defaultPath?: string): Promise<string | null> {
    return invoke<string | null>("pick_folder_dialog");
  }

  onThemeChanged(handler: (manifest: ThemeManifest) => void): void {
    void getCurrentWebviewWindow().listen<ThemeManifest>("theme-changed", (e) => handler(e.payload));
  }

  onSettingsChanged(handler: (settings: Settings) => void): void {
    void getCurrentWebviewWindow().listen<Settings>("settings-changed", (e) => handler(e.payload));
  }

  onRemotePolicyChanged(handler: (allowRemote: boolean) => void): void {
    void getCurrentWebviewWindow().listen<boolean>("remote-policy-changed", (e) => handler(e.payload));
  }

  onWindowFlagsChanged(handler: (flags: WindowFlags) => void): void {
    void getCurrentWebviewWindow().listen<WindowFlags>("window-flags-changed", (e) => handler(e.payload));
  }

  onDocumentOpened(handler: (doc: DocumentSnapshot) => void): void {
    void getCurrentWebviewWindow().listen<DocumentSnapshot>("document-opened", (e) => handler(e.payload));
  }

  onCloseRequested(handler: () => void): void {
    void getCurrentWebviewWindow().listen("close-requested", () => handler());
  }

  onMenuEvent(handler: (event: string, payload: unknown) => void): void {
    const win = getCurrentWebviewWindow();
    for (const eventName of MENU_EVENTS) {
      void win.listen(eventName, (e) => handler(eventName, e.payload));
    }
  }
}

export function createTauriBackend(): Backend {
  return new TauriBackend();
}
