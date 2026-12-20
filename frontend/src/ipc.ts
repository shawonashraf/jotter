// Editor's IPC boundary with the Rust Tauri shell (`src/commands.rs`, `src/settings.rs`,
// `src/state.rs`, `src/windows.rs`, `src/menu.rs`).
// In plain browsers and unit tests without Tauri globals, `createMemoryBackend()` stands in.
//
// Adapted from Marpora (`web/src/ipc.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import type { Flavor } from "./md";

export type { Flavor };

export type Appearance = "Light" | "Dark" | "Auto";

export interface ThemeSelection {
  light: string;
  dark: string;
  appearance: Appearance;
}

export interface WindowFlags {
  sidebar: boolean;
  sourceMode: boolean;
  focusMode: boolean;
  typewriterMode: boolean;
  readOnly: boolean;
  showStatusBar: boolean;
}

export interface Patch {
  baseVersion: number;
  start: number;
  delete: number;
  insert: string[];
}

export interface PatchResponse {
  version: number;
  dirty: boolean;
}

export interface RemotePatch {
  version: number;
  start: number;
  delete: number;
  insert: unknown[];
}

export interface ThemeManifest {
  name: string;
  source: "custom-protocol" | "builtin";
  themeCssUrl: string | null;
  baseUserCssUrl: string | null;
  themeUserCssUrl: string | null;
  stylesheets: string[];
  appearance: Appearance;
}

/** Matches `DocumentSnapshot` in `src/commands.rs`. */
export interface OpenedDoc {
  label: string;
  path: string | null;
  source: string;
  version: number;
  dirty: boolean;
  bom: "utf8" | null;
  lineEnding: string;
  workspaceRoot: string | null;
  flags: WindowFlags;
  flavor: Flavor;
  allowRemote: boolean;
  theme: ThemeManifest;
}

export type DocumentSnapshot = OpenedDoc;

export interface OpenOutcome {
  action: "focused" | "loaded" | "opened_new_window";
  label: string;
  document: DocumentSnapshot | null;
}

export interface RenameOutcome {
  oldPath: string;
  newPath: string;
  currentDocument: DocumentSnapshot | null;
}

export interface DeleteOutcome {
  deletedPath: string;
  resetCurrent: boolean;
  currentDocument: DocumentSnapshot | null;
}

export interface SaveResponse {
  path: string;
  version: number;
}

export interface ReloadResponse {
  patch: RemotePatch;
  source: string;
  version: number;
  dirty: boolean;
  fullReload: boolean;
  bom: "utf8" | null;
  lineEnding: string;
}

/** App preferences matching `src/settings.rs` (`#[serde(rename_all = "camelCase")]`). */
export interface Settings {
  appearance: Appearance;
  theme: ThemeSelection;
  allowRemote: boolean;
  allowYamlExportSettings: boolean;
  workspaceRoot: string | null;
  flavor: Flavor;
  autoNumberMath: boolean;
  showStatusBar: boolean;
  themesDir: string | null;
}

export interface FileEntry {
  path: string;
  relativePath: string;
  name: string;
  isDir: boolean;
  depth: number;
}

export interface FileTree {
  root: string;
  entries: FileEntry[];
  truncated: boolean;
}

/** Matches `jotter_theme_service::ThemeInfo` (snake_case field `has_user_css`). */
export interface ThemeInfo {
  name: string;
  path: string;
  has_user_css: boolean;
}

export interface BlockedResourceEntry {
  url: string;
  directive: string;
}

export type ExternalChangeStatus = "unchanged" | "modified" | "deleted";

export type ExportFormat = "html" | "html_plain" | "pdf" | "png" | "image";

export interface ExportResponse {
  path: string;
  transformations: string[];
  blockedResources: string[];
  ignoredYamlSettings: string[];
}

export interface RenderedItem {
  source: string;
  display?: boolean;
  kind?: string;
  svg: string;
}

export interface RenderPayload {
  math: RenderedItem[];
  diagrams: RenderedItem[];
}

export interface AppInfo {
  name: string;
  version: string;
}

export interface ViewTogglePayload {
  flag: keyof WindowFlags;
  enabled: boolean;
}

export interface ExportMenuPayload {
  format: ExportFormat;
  styled: boolean;
}

export interface Backend {
  appInfo(): Promise<AppInfo>;
  initialDocument(): Promise<OpenedDoc>;
  applyPatch(patch: Patch): Promise<PatchResponse>;
  replaceSource(source: string): Promise<RemotePatch>;
  newDocument(): Promise<DocumentSnapshot>;
  openFileDialog(): Promise<OpenOutcome | null>;
  openPath(path: string, inCurrentWindow?: boolean): Promise<OpenOutcome>;
  openFolderDialog(): Promise<FileTree | null>;
  listFiles(): Promise<FileTree | null>;
  recentFiles(): Promise<string[]>;
  createFile(parentDir: string | null, name: string): Promise<string>;
  createFolder(parentDir: string | null, name: string): Promise<string>;
  renameEntry(path: string, newName: string): Promise<RenameOutcome>;
  deleteEntry(path: string): Promise<DeleteOutcome>;
  saveDocument(): Promise<SaveResponse>;
  saveDocumentAs(path?: string | null): Promise<SaveResponse | null>;
  reloadDocument(): Promise<ReloadResponse>;
  checkExternalChange(): Promise<ExternalChangeStatus>;
  listThemes(): Promise<ThemeInfo[]>;
  themeManifest(name?: string | null): Promise<ThemeManifest>;
  getSettings(): Promise<Settings>;
  updateSettings(settings: Settings): Promise<Settings>;
  reportBlockedResource(url: string, directive: string): Promise<void>;
  blockedResources(): Promise<BlockedResourceEntry[]>;
  exportDocument(format: ExportFormat, destination?: string | null, styled?: boolean | null): Promise<ExportResponse | null>;
  exportRenderComplete(requestId: string, payload: RenderPayload): Promise<void>;
  setWindowFlags(flags: WindowFlags): Promise<WindowFlags>;
  cancelClose(): Promise<void>;
  confirmClose(): Promise<void>;
  openPreferences(): Promise<void>;
  openAbout(): Promise<void>;
  newWindow(): Promise<string>;
  pickFolder(defaultPath?: string): Promise<string | null>;

  onThemeChanged(handler: (manifest: ThemeManifest) => void): void;
  onSettingsChanged(handler: (settings: Settings) => void): void;
  onRemotePolicyChanged(handler: (allowRemote: boolean) => void): void;
  onWindowFlagsChanged(handler: (flags: WindowFlags) => void): void;
  onDocumentOpened(handler: (doc: DocumentSnapshot) => void): void;
  onCloseRequested(handler: () => void): void;
  onMenuEvent(handler: (event: string, payload: unknown) => void): void;
}

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export const DEFAULT_SETTINGS: Settings = {
  appearance: "Auto",
  theme: {
    light: "jotter-light",
    dark: "jotter-dark",
    appearance: "Auto",
  },
  allowRemote: true,
  allowYamlExportSettings: false,
  workspaceRoot: null,
  flavor: { inlineMath: false, highlight: false, subscript: false, superscript: false },
  autoNumberMath: true,
  showStatusBar: true,
  themesDir: null,
};

export const DEFAULT_FLAGS: WindowFlags = {
  sidebar: false,
  sourceMode: false,
  focusMode: false,
  typewriterMode: false,
  readOnly: false,
  showStatusBar: true,
};

export function activeThemeName(settings: Settings): string {
  const dark =
    settings.appearance === "Dark" ||
    (settings.appearance === "Auto" &&
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-color-scheme: dark)").matches);
  return dark ? settings.theme.dark : settings.theme.light;
}

export function report(err: unknown): void {
  console.error("[jotter]", err);
}

function assetProtocolOrigin(): string {
  if (typeof window !== "undefined" && window.location?.protocol === "tauri:") {
    return "jotter-asset://localhost";
  }
  return "http://jotter-asset.localhost";
}

/**
 * Resolve an image or media URL for the live editor.
 * Preserves `data:`, `blob:`, `http://`, `https://`, `//`, and `#` URLs untouched,
 * and rewrites relative local paths to the window-scoped `jotter-asset` protocol
 * when running inside Tauri.
 */
export function resolveAssetUrl(src: string, windowLabel: string, isTauri: boolean = inTauri): string {
  const trimmed = src.trim();
  if (!trimmed || trimmed.startsWith("#")) return src;
  const lower = trimmed.toLowerCase();
  if (
    lower.startsWith("data:") ||
    lower.startsWith("blob:") ||
    lower.startsWith("http://") ||
    lower.startsWith("https://") ||
    lower.startsWith("//")
  ) {
    return src;
  }
  if (!isTauri) return src;
  const suffixIndex = trimmed.search(/[?#]/);
  const pathPart = suffixIndex >= 0 ? trimmed.slice(0, suffixIndex) : trimmed;
  const suffix = suffixIndex >= 0 ? trimmed.slice(suffixIndex) : "";
  const segments = pathPart
    .split(/[\\/]+/)
    .filter((segment) => segment.length > 0 && segment !== ".")
    .map(encodeURIComponent);
  if (segments.length === 0) return src;
  return `${assetProtocolOrigin()}/${encodeURIComponent(windowLabel)}/${segments.join("/")}${suffix}`;
}

export async function connect(): Promise<Backend> {
  if (inTauri) {
    const { createTauriBackend } = await import("./ipc-tauri");
    return createTauriBackend();
  }
  return createMemoryBackend();
}

function splitBlocksFallback(text: string): string[] {
  const trimmed = text.replace(/\r\n/g, "\n").trimEnd();
  return trimmed ? trimmed.split(/\n{2,}/) : [];
}

function bundledManifest(name: string, appearance: Appearance): ThemeManifest {
  const url = `/themes/${name === "jotter-dark" ? "jotter-dark" : "jotter-light"}.css`;
  return {
    name,
    source: "builtin",
    themeCssUrl: url,
    baseUserCssUrl: null,
    themeUserCssUrl: null,
    stylesheets: [url],
    appearance,
  };
}

/** In-memory backend for plain browser dev and unit tests. */
export class MemoryBackend implements Backend {
  private blocks: string[] | null = null;
  private version = 0;
  private saved = 0;
  private path: string | null = null;
  private flags: WindowFlags = { ...DEFAULT_FLAGS };
  private current: Settings = {
    ...DEFAULT_SETTINGS,
    theme: { ...DEFAULT_SETTINGS.theme },
    flavor: { ...DEFAULT_SETTINGS.flavor },
  };
  private blocked: BlockedResourceEntry[] = [];
  private themeHandlers: ((m: ThemeManifest) => void)[] = [];
  private settingsHandlers: ((s: Settings) => void)[] = [];
  private remotePolicyHandlers: ((allow: boolean) => void)[] = [];
  private flagsHandlers: ((f: WindowFlags) => void)[] = [];
  private openedHandlers: ((d: DocumentSnapshot) => void)[] = [];
  private closeHandlers: (() => void)[] = [];
  private menuHandlers: ((event: string, payload: unknown) => void)[] = [];

  /** Test hook: workspace entries displayed in the Files sidebar tab. */
  files: FileTree | null = null;
  /** Test hook: recent file paths. */
  recent: string[] = [];
  /** Test hook: discovered external themes. */
  themes: ThemeInfo[] = [];

  constructor(private source = "") {}

  async appInfo(): Promise<AppInfo> {
    return { name: "Jotter", version: "0.1.0" };
  }

  async initialDocument(): Promise<OpenedDoc> {
    return {
      label: "main",
      path: this.path,
      source: this.source,
      version: this.version,
      dirty: this.saved !== this.version,
      bom: null,
      lineEnding: "Lf",
      workspaceRoot: this.files?.root ?? null,
      flags: { ...this.flags },
      flavor: { ...this.current.flavor },
      allowRemote: this.current.allowRemote,
      theme: await this.themeManifest(),
    };
  }

  async applyPatch(patch: Patch): Promise<PatchResponse> {
    if (patch.baseVersion !== this.version) {
      throw new Error(`version mismatch: expected ${this.version}, got ${patch.baseVersion}`);
    }
    this.blocks ??= splitBlocksFallback(this.source);
    this.blocks.splice(patch.start, patch.delete, ...patch.insert);
    this.source = this.blocks.length ? `${this.blocks.join("\n\n")}\n` : "";
    this.version += 1;
    return { version: this.version, dirty: this.saved !== this.version };
  }

  async replaceSource(source: string): Promise<RemotePatch> {
    const oldLen = (this.blocks ?? splitBlocksFallback(this.source)).length;
    this.source = source;
    this.blocks = null;
    this.version += 1;
    return { version: this.version, start: 0, delete: oldLen, insert: [] };
  }

  async newDocument(): Promise<DocumentSnapshot> {
    this.path = null;
    this.source = "";
    this.blocks = null;
    this.version += 1;
    this.saved = this.version;
    return this.initialDocument();
  }

  async openFileDialog(): Promise<OpenOutcome | null> {
    return null;
  }

  async openPath(path: string, _inCurrentWindow?: boolean): Promise<OpenOutcome> {
    this.path = path;
    const doc = await this.initialDocument();
    return { action: "loaded", label: doc.label, document: doc };
  }

  async openFolderDialog(): Promise<FileTree | null> {
    return this.files;
  }

  async listFiles(): Promise<FileTree | null> {
    return this.files;
  }

  async recentFiles(): Promise<string[]> {
    return [...this.recent];
  }

  async createFile(parentDir: string | null, name: string): Promise<string> {
    const trimmed = name.trim();
    const fileName = trimmed.includes(".") ? trimmed : `${trimmed}.md`;
    const root = this.files?.root ?? "";
    const base = parentDir || root;
    const fullPath = base ? `${base.replace(/[\\/]+$/, "")}/${fileName}` : fileName;
    if (this.files) {
      const parentEntry = this.files.entries.find((e) => e.path === base);
      const depth = base === this.files.root ? 0 : (parentEntry ? parentEntry.depth + 1 : 0);
      const rel = fullPath.startsWith(`${this.files.root}/`)
        ? fullPath.slice(this.files.root.length + 1)
        : fileName;
      this.files = {
        ...this.files,
        entries: [
          ...this.files.entries,
          { path: fullPath, relativePath: rel, name: fileName, isDir: false, depth },
        ],
      };
    }
    return fullPath;
  }

  async createFolder(parentDir: string | null, name: string): Promise<string> {
    const dirName = name.trim();
    const root = this.files?.root ?? "";
    const base = parentDir || root;
    const fullPath = base ? `${base.replace(/[\\/]+$/, "")}/${dirName}` : dirName;
    if (this.files) {
      const parentEntry = this.files.entries.find((e) => e.path === base);
      const depth = base === this.files.root ? 0 : (parentEntry ? parentEntry.depth + 1 : 0);
      const rel = fullPath.startsWith(`${this.files.root}/`)
        ? fullPath.slice(this.files.root.length + 1)
        : dirName;
      this.files = {
        ...this.files,
        entries: [
          ...this.files.entries,
          { path: fullPath, relativePath: rel, name: dirName, isDir: true, depth },
        ],
      };
    }
    return fullPath;
  }

  async renameEntry(path: string, newName: string): Promise<RenameOutcome> {
    const trimmed = newName.trim();
    const idx = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
    const parent = idx >= 0 ? path.slice(0, idx) : "";
    const nextPath = parent ? `${parent}/${trimmed}` : trimmed;
    if (this.files) {
      this.files = {
        ...this.files,
        entries: this.files.entries.map((e) => {
          if (e.path === path) {
            return { ...e, path: nextPath, name: trimmed };
          }
          if (e.path.startsWith(`${path}/`)) {
            return { ...e, path: `${nextPath}${e.path.slice(path.length)}` };
          }
          return e;
        }),
      };
    }
    let currentDocument: DocumentSnapshot | null = null;
    if (this.path === path) {
      this.path = nextPath;
      currentDocument = await this.initialDocument();
    } else if (this.path?.startsWith(`${path}/`)) {
      this.path = `${nextPath}${this.path.slice(path.length)}`;
      currentDocument = await this.initialDocument();
    }
    return { oldPath: path, newPath: nextPath, currentDocument };
  }

  async deleteEntry(path: string): Promise<DeleteOutcome> {
    if (this.files) {
      this.files = {
        ...this.files,
        entries: this.files.entries.filter((e) => e.path !== path && !e.path.startsWith(`${path}/`)),
      };
    }
    let resetCurrent = false;
    let currentDocument: DocumentSnapshot | null = null;
    if (this.path === path || this.path?.startsWith(`${path}/`)) {
      resetCurrent = true;
      currentDocument = await this.newDocument();
    }
    return { deletedPath: path, resetCurrent, currentDocument };
  }

  async saveDocument(): Promise<SaveResponse> {
    if (!this.path) throw new Error("no file path; use Save As");
    this.saved = this.version;
    return { path: this.path, version: this.version };
  }

  async saveDocumentAs(path?: string | null): Promise<SaveResponse | null> {
    this.path = path ?? "untitled.md";
    this.saved = this.version;
    return { path: this.path, version: this.version };
  }

  async reloadDocument(): Promise<ReloadResponse> {
    this.saved = this.version;
    return {
      patch: { version: this.version, start: 0, delete: 0, insert: [] },
      source: this.source,
      version: this.version,
      dirty: false,
      fullReload: false,
      bom: null,
      lineEnding: "Lf",
    };
  }

  async checkExternalChange(): Promise<ExternalChangeStatus> {
    return "unchanged";
  }

  async listThemes(): Promise<ThemeInfo[]> {
    return [...this.themes];
  }

  async themeManifest(name?: string | null): Promise<ThemeManifest> {
    const requested = name && name.length > 0 ? name : activeThemeName(this.current);
    if (requested === "jotter-light" || requested === "jotter-dark") {
      return bundledManifest(requested, this.current.appearance);
    }
    const found = this.themes.find((t) => t.name === requested);
    if (!found) {
      const fallback = this.current.appearance === "Dark" ? "jotter-dark" : "jotter-light";
      return bundledManifest(fallback, this.current.appearance);
    }
    const encoded = encodeURIComponent(found.name);
    const themeCssUrl = `http://jotter-theme.localhost/${encoded}.css`;
    const baseUserCssUrl = `http://jotter-theme.localhost/base.user.css`;
    const themeUserCssUrl = found.has_user_css ? `http://jotter-theme.localhost/${encoded}.user.css` : null;
    return {
      name: found.name,
      source: "custom-protocol",
      themeCssUrl,
      baseUserCssUrl,
      themeUserCssUrl,
      stylesheets: [themeCssUrl, baseUserCssUrl, ...(themeUserCssUrl ? [themeUserCssUrl] : [])],
      appearance: this.current.appearance,
    };
  }

  async getSettings(): Promise<Settings> {
    return {
      ...this.current,
      theme: { ...this.current.theme },
      flavor: { ...this.current.flavor },
    };
  }

  async updateSettings(settings: Settings): Promise<Settings> {
    const prevRemote = this.current.allowRemote;
    const prevTheme = JSON.stringify(this.current.theme) + this.current.appearance + (this.current.themesDir ?? "");
    this.current = {
      ...settings,
      theme: { ...settings.theme },
      flavor: { ...settings.flavor },
    };
    const next = await this.getSettings();
    const nextTheme = JSON.stringify(next.theme) + next.appearance + (next.themesDir ?? "");
    if (prevTheme !== nextTheme) {
      const manifest = await this.themeManifest();
      for (const h of this.themeHandlers) h(manifest);
    }
    if (prevRemote !== next.allowRemote) {
      for (const h of this.remotePolicyHandlers) h(next.allowRemote);
    }
    for (const h of this.settingsHandlers) h(next);
    return next;
  }

  async reportBlockedResource(url: string, directive: string): Promise<void> {
    if (!this.blocked.some((e) => e.url === url && e.directive === directive)) {
      this.blocked.push({ url, directive });
    }
  }

  async blockedResources(): Promise<BlockedResourceEntry[]> {
    return [...this.blocked];
  }

  async exportDocument(): Promise<ExportResponse | null> {
    return null;
  }

  async exportRenderComplete(): Promise<void> {}

  async setWindowFlags(flags: WindowFlags): Promise<WindowFlags> {
    this.flags = { ...flags };
    for (const h of this.flagsHandlers) h({ ...this.flags });
    return { ...this.flags };
  }

  async cancelClose(): Promise<void> {}

  async confirmClose(): Promise<void> {}

  async openPreferences(): Promise<void> {}

  async openAbout(): Promise<void> {}

  async newWindow(): Promise<string> {
    return "doc-2";
  }

  async pickFolder(): Promise<string | null> {
    return null;
  }

  onThemeChanged(handler: (manifest: ThemeManifest) => void): void {
    this.themeHandlers.push(handler);
  }

  onSettingsChanged(handler: (settings: Settings) => void): void {
    this.settingsHandlers.push(handler);
  }

  onRemotePolicyChanged(handler: (allowRemote: boolean) => void): void {
    this.remotePolicyHandlers.push(handler);
  }

  onWindowFlagsChanged(handler: (flags: WindowFlags) => void): void {
    this.flagsHandlers.push(handler);
  }

  onDocumentOpened(handler: (doc: DocumentSnapshot) => void): void {
    this.openedHandlers.push(handler);
  }

  onCloseRequested(handler: () => void): void {
    this.closeHandlers.push(handler);
  }

  onMenuEvent(handler: (event: string, payload: unknown) => void): void {
    this.menuHandlers.push(handler);
  }
}

export function createMemoryBackend(initialSource = ""): MemoryBackend {
  return new MemoryBackend(initialSource);
}
