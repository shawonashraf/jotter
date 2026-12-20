// Sidebar file list utilities, sorting, natural dates, and Quick Open ranking.
//
// Adapted from Marpora (`web/src/chrome/library.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

/** `name` split into `[stem, ext]` (extension includes its leading dot). */
export function splitName(name: string, isDirectory = false): [string, string] {
  const dot = name.lastIndexOf(".");
  return dot < 0 || isDirectory ? [name, ""] : [name.slice(0, dot), name.slice(dot)];
}

const isFenceLine = (line: string) => /^\s*---\s*$/.test(line);

function plain(text: string): string {
  return text
    .replace(/^\s*(([\n#>]+)|([-=*`\s]{3,}))/gm, "")
    .replace(/\s*[*_`$=]+\s*/gm, " ")
    .replace(/\[([^\]]+)\]\([^)]*\)/gm, "$1");
}

function frontMatterValue(lines: string[], at: number, value: string): string {
  const indent = (lines[at].match(/^\s*/) ?? [""])[0].length;
  for (let i = at + 1; i < lines.length; i++) {
    const line = lines[i];
    const lineIndent = (line.match(/^\s*/) ?? [""])[0].length;
    if (isFenceLine(line) || (lineIndent <= indent && line.includes(":"))) return value;
    value += `\n${line}`;
  }
  return value;
}

export function summaryOf(text: string): string {
  text = text.replace(/^[﻿​]+/, "").replace(/\r\n?/g, "\n");
  const lines = text.split("\n");
  if (!isFenceLine(lines[0])) return plain(text);
  const parts: string[] = [];
  for (let i = 1; i < lines.length; i++) {
    if (isFenceLine(lines[i])) {
      if (parts.length < 3) parts.push(plain(lines.slice(i + 1).join("\n") || text));
      return parts.join("\n");
    }
    const m =
      /^\s*(title)\s*:(.+)$/.exec(lines[i]) ??
      /^\s*(subtitle)\s*:(.+)$/.exec(lines[i]) ??
      /^\s*(overview|summary|description|excerpt)\s*:(.+)$/.exec(lines[i]);
    if (m) {
      const value = frontMatterValue(lines, i, m[2]);
      if (value.trim()) parts.push(value.trim());
    }
  }
  return parts.join("\n");
}

export function summaryLines(summary: string): string[] {
  return summary.replace(/([^\s]+)\s*\n+/g, "$1\u0000").split("\u0000");
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const pad = (n: number) => (n > 9 ? "" : "0") + n;

export function naturalDate(date: Date, now = new Date()): string {
  const seconds = (now.getTime() - date.getTime()) / 1000;
  if (seconds < 30) return "just now";
  if (seconds < 60) return "1 minute ago";
  if (seconds < 3600) return `${Math.floor((30 + seconds) / 60)} minutes ago`;
  if (seconds < 18000 && now.getDay() === date.getDay()) return `${pad(date.getHours())}:${pad(date.getMinutes())}`;
  if (seconds < 172800 && now.getDay() === (date.getDay() + 1) % 7) return "Yesterday";
  if (seconds < 518400) return `${Math.floor(seconds / 86400)} days ago`;
  if (now.getFullYear() === date.getFullYear()) return `${MONTHS[date.getMonth()]} ${pad(date.getDate())}`;
  return [date.getFullYear(), pad(date.getMonth() + 1), pad(date.getDate())].join("-");
}

const CHUNK = /([.,\s+-]+|\d+)/;
const MONTH =
  /^(?:(jan(?:uary)?)|(feb(?:ruary)?)|(mar(?:ch)?)|(apr(?:il))|(may)|(jun(?:e)?)|(jul(?:y)?)|(aug(?:ust)?)|(sep(?:tember)?)|(oct(?:ober)?)|(nov(?:ember)?)|(dec(?:ember)?))$/;

function monthIndex(word: string): number {
  const m = MONTH.exec(word);
  return m ? m.findIndex((g, i) => i > 0 && !!g) : -1;
}

export function naturalCompare(a: string, b: string): number {
  const xs = a.toLowerCase().split(CHUNK).filter(Boolean);
  const ys = b.toLowerCase().split(CHUNK).filter(Boolean);
  for (let i = 0; i < Math.min(xs.length, ys.length); i++) {
    const [x, y] = [xs[i], ys[i]];
    if (x === y) continue;
    const [xn, yn] = [/^\d/.test(x), /^\d/.test(y)];
    let d: number;
    if (xn && yn) d = Number(x) - Number(y);
    else if (xn || yn) d = xn ? 1 : -1;
    else {
      const [xm, ym] = [monthIndex(x), monthIndex(y)];
      d = xm > 0 && ym > 0 ? xm - ym : x.localeCompare(y);
    }
    if (d) return d;
  }
  return xs.length - ys.length;
}

export const SortType = {
  CreateDateDescend: -3,
  DateDescend: -2,
  AlphabetDescend: -1,
  NaturalDescend: -10,
  Natural: 0,
  Alphabet: 1,
  Date: 2,
  CreateDate: 3,
} as const;

export function basename(path: string): string {
  const normalized = path.replace(/\\/g, "/");
  return normalized.slice(normalized.lastIndexOf("/") + 1);
}

export function dirname(path: string): string {
  const normalized = path.replace(/\\/g, "/");
  const idx = normalized.lastIndexOf("/");
  return idx >= 0 ? normalized.slice(0, idx) : "";
}

export function abbreviate(path: string, home: string | null): string {
  if (!home) return path;
  const p = path.replace(/\\/g, "/");
  const h = home.replace(/\\/g, "/");
  return p.startsWith(`${h}/`) ? `~${p.slice(h.length)}` : path;
}

export interface QuickItem {
  name: string;
  path: string;
  modified: number;
}

export function queryTerms(query: string): string[] {
  return query
    .replace(/[()'"%\\/.?]/g, " ")
    .split(/\s+/)
    .filter(Boolean)
    .map((w) => w.replace(/[.+?^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*"));
}

function termScore(text: string, term: RegExp): number {
  const m = term.exec(text.normalize());
  if (!m) return 0;
  const before = m[1] ?? "";
  const after = m[3] ?? "";
  return 4 - before.length - (/\w/.test(before) ? 1 : 0) - (/\w/.test(after) ? 1 : 0);
}

export function quickPath(path: string, root: string | null, home: string | null): string {
  const p = path.replace(/\\/g, "/");
  const dir = p.slice(0, p.lastIndexOf("/") + 1);
  if (root) {
    const r = root.replace(/\\/g, "/");
    if (dir.startsWith(`${r}/`)) return dir.slice(r.lastIndexOf("/") + 1);
  }
  const shown = abbreviate(dir, home);
  return shown.length > 60 ? `${shown.slice(0, 30)}...${shown.slice(-30)}` : shown;
}

export function rankQuick(items: QuickItem[], query: string, root: string | null, home: string | null): QuickItem[] {
  const r = root?.replace(/\\/g, "/") ?? null;
  const inRoot = (p: string) => !!r && p.replace(/\\/g, "/").startsWith(`${r}/`);
  const terms = queryTerms(query).map((t) => new RegExp(`(.)?(${t})(.)?`, "i"));
  if (!terms.length) {
    return [...items].sort((a, b) => Number(inRoot(b.path)) - Number(inRoot(a.path)) || b.modified - a.modified);
  }
  const scored: [QuickItem, number][] = [];
  for (const item of items) {
    let score = 0;
    for (const term of terms) {
      const s = 2 * termScore(item.name, term) || termScore(quickPath(item.path, root, home), term);
      if (!s) {
        score = 0;
        break;
      }
      score += s;
    }
    if (!score) continue;
    scored.push([item, score + (inRoot(item.path) ? 3 : 0)]);
  }
  return scored.sort((a, b) => b[1] - a[1] || b[0].modified - a[0].modified).map(([item]) => item);
}

export function highlight(text: string, query: string): [string, boolean][] {
  const terms = queryTerms(query);
  if (!terms.length) return [[text, false]];
  const re = new RegExp(`(${terms.join("|")})`, "gi");
  const out: [string, boolean][] = [];
  let at = 0;
  for (const m of text.matchAll(re)) {
    if (!m[0]) continue;
    if (m.index > at) out.push([text.slice(at, m.index), false]);
    out.push([m[0], true]);
    at = m.index + m[0].length;
  }
  if (at < text.length) out.push([text.slice(at), false]);
  return out;
}
