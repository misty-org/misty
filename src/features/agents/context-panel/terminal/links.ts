// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import type { IBufferRange, ILink, ILinkProvider, Terminal } from "@xterm/xterm";
import { filesAPI } from "@/features/agents/context-panel/files/files_api";

const PATH_CANDIDATE = /(?:[A-Za-z]:[\\/](?![\\/])|\/)[^\s`"'<>|]+(?: [^\s`"'<>|]+)*/g;

const TRAILING_NOISE = /[,;:!?)\]}"']+$/;

const URL_CANDIDATE = /\bhttps?:\/\/[^\s`"'<>|]+/g;
// Keep bare development ports local to explicitly attached desktop terminals.
// A boundary token avoids turning e-mail addresses and path segments into links.
const DEVELOPMENT_URL =
  /\bhttps?:\/\/[^\s`"'<>|]+|(?:^|[\s(`"'<])((?:localhost|127\.0\.0\.1|\[::1\]):\d+[^\s`"'<>|]*)/gi;
const URL_TRAILING_NOISE = /[,;:!?.)\]}"']+$/;

const MAX_LINKS_PER_LINE = 16;
const MAX_PROBE_STEPS = 8;
const MAX_LOGICAL_ROWS = 10;
const MAX_CACHE_ENTRIES = 500;

interface LogicalRow {
  y: number;
  start: number;
  length: number;
}

interface LogicalLine {
  text: string;
  rows: LogicalRow[];
}

function normalize(path: string): string {
  return path.replace(/\\/g, "/").replace(/\/+$/, "");
}

export function isPathUnder(path: string, folder: string): boolean {
  const target = normalize(path);
  const base = normalize(folder);
  if (!base || target.split("/").includes("..")) return false;
  const windows = /^[a-z]:\//i.test(base);
  const [t, b] = windows ? [target.toLowerCase(), base.toLowerCase()] : [target, base];
  return t === b || t.startsWith(`${b}/`);
}

function parentAndName(path: string): [string, string] | null {
  const clean = path.replace(/[\\/]+$/, "");
  const cut = Math.max(clean.lastIndexOf("/"), clean.lastIndexOf("\\"));
  if (cut <= 0) return null;
  return [clean.slice(0, cut), clean.slice(cut + 1)];
}

export async function probePath(path: string, cwd: string): Promise<{ isDir: boolean } | null> {
  // Never enumerate a parent outside the approved root. A displayed root
  // already denotes the directory that owns this local terminal.
  if (!isPathUnder(path, cwd)) return null;
  if (isPathUnder(cwd, path)) return { isDir: true };
  const split = parentAndName(path);
  if (!split) return null;
  const [parent, name] = split;
  try {
    const entries = await filesAPI.listDir(parent);
    const found = entries.find((entry) => entry.name === name);
    return found ? { isDir: found.isDir } : null;
  } catch {
    return null;
  }
}

export interface ResolvedPath {
  path: string;
  isDir: boolean;
}

// Each xterm instance belongs to one terminal. Never reuse a path result
// from another Space, account or previous attachment to the same directory.
let probeCaches = new WeakMap<Terminal, Map<string, Promise<ResolvedPath | null>>>();

async function probe(raw: string, cwd: string): Promise<ResolvedPath | null> {
  let candidate = raw.replace(TRAILING_NOISE, "");
  if (!candidate || !isPathUnder(candidate, cwd)) return null;
  for (let step = 0; step < MAX_PROBE_STEPS && candidate; step += 1) {
    const found = await probePath(candidate, cwd);
    if (found) return { path: candidate, isDir: found.isDir };
    const cut = candidate.lastIndexOf(" ");
    if (cut < 0) break;
    candidate = candidate.slice(0, cut).replace(TRAILING_NOISE, "");
  }
  return null;
}

function resolveCandidate(term: Terminal, raw: string, cwd: string): Promise<ResolvedPath | null> {
  const probeCache = probeCaches.get(term) ?? new Map<string, Promise<ResolvedPath | null>>();
  probeCaches.set(term, probeCache);
  const key = `${cwd}\n${raw}`;
  let cached = probeCache.get(key);
  if (!cached) {
    if (probeCache.size >= MAX_CACHE_ENTRIES) probeCache.clear();
    cached = probe(raw, cwd);
    probeCache.set(key, cached);
    // Output paths are often printed before the file is written.
    void cached.then((result) => {
      if (!result && probeCache.get(key) === cached) probeCache.delete(key);
    });
  }
  return cached;
}

export function clearLinkCache(): void {
  probeCaches = new WeakMap();
}

function logicalLineAt(term: Terminal, y: number): LogicalLine | null {
  const buffer = term.buffer.active;
  let first = y - 1;
  let line = buffer.getLine(first);
  if (!line) return null;
  while (line.isWrapped && first > 0) {
    first -= 1;
    const previous = buffer.getLine(first);
    if (!previous) break;
    line = previous;
  }
  const rows: LogicalRow[] = [];
  let text = "";
  let rowIndex = first;
  while (rows.length < MAX_LOGICAL_ROWS) {
    const row = buffer.getLine(rowIndex);
    if (!row) break;
    const rowText = row.translateToString(false);
    rows.push({ y: rowIndex + 1, start: text.length, length: rowText.length });
    text += rowText;
    const next = buffer.getLine(rowIndex + 1);
    if (!next?.isWrapped) break;
    rowIndex += 1;
  }
  return { text: text.trimEnd(), rows };
}

function cellWidth(text: string): number {
  let cells = 0;
  for (const ch of text) {
    const cp = ch.codePointAt(0) ?? 0;
    cells +=
      (cp >= 0x1100 && cp <= 0x115f) ||
      cp === 0x2329 ||
      cp === 0x232a ||
      (cp >= 0x2e80 && cp <= 0xa4cf && cp !== 0x303f) ||
      (cp >= 0xac00 && cp <= 0xd7a3) ||
      (cp >= 0xf900 && cp <= 0xfaff) ||
      (cp >= 0xfe10 && cp <= 0xfe19) ||
      (cp >= 0xfe30 && cp <= 0xfe6f) ||
      (cp >= 0xff00 && cp <= 0xff60) ||
      (cp >= 0xffe0 && cp <= 0xffe6) ||
      (cp >= 0x1f000 && cp <= 0x1faff) ||
      (cp >= 0x20000 && cp <= 0x3fffd)
        ? 2
        : 1;
  }
  return cells;
}

function locate(log: LogicalLine, index: number): { x: number; y: number } {
  let row = log.rows[0];
  for (const candidate of log.rows) {
    if (index < candidate.start + candidate.length) {
      row = candidate;
      break;
    }
    row = candidate;
  }
  return { x: cellWidth(log.text.slice(row.start, index)) + 1, y: row.y };
}

function rangeOf(log: LogicalLine, start: number, length: number): IBufferRange {
  return { start: locate(log, start), end: locate(log, start + length - 1) };
}

export function isMacPlatform(): boolean {
  return typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);
}

export function holdsLinkModifier(
  event: Pick<MouseEvent, "altKey" | "ctrlKey" | "metaKey">,
  mac: boolean = isMacPlatform(),
): boolean {
  return mac ? event.altKey || event.metaKey : event.ctrlKey;
}

export function createPathLinkProvider(options: {
  term: Terminal;
  cwd: string;
  onActivate: (target: ResolvedPath) => void;
}): ILinkProvider {
  const { term, cwd, onActivate } = options;
  return {
    provideLinks(y, callback) {
      const log = logicalLineAt(term, y);
      if (!log || !/[\\/]/.test(log.text)) {
        callback(undefined);
        return;
      }
      const matches: { start: number; raw: string }[] = [];
      PATH_CANDIDATE.lastIndex = 0;
      let match: RegExpExecArray | null;
      while ((match = PATH_CANDIDATE.exec(log.text)) !== null) {
        if (matches.length >= MAX_LINKS_PER_LINE) break;
        const before = match.index > 0 ? log.text[match.index - 1] : "";
        if (before === "/" || before === ":" || /[\w.]/.test(before)) continue;
        if (match[0].startsWith("//")) continue;
        matches.push({ start: match.index, raw: match[0] });
      }
      if (matches.length === 0) {
        callback(undefined);
        return;
      }
      void Promise.all(matches.map((m) => resolveCandidate(term, m.raw, cwd))).then((resolved) => {
        const links: ILink[] = [];
        resolved.forEach((target, i) => {
          if (!target) return;
          links.push({
            range: rangeOf(log, matches[i].start, target.path.length),
            text: target.path,
            decorations: { pointerCursor: true, underline: true },
            activate: (event) => {
              if (holdsLinkModifier(event)) onActivate(target);
            },
          });
        });
        callback(links.length > 0 ? links : undefined);
      });
    },
  };
}

export function createUrlLinkProvider(options: {
  term: Terminal;
  onActivate: (url: string) => void;
  herdr?: boolean;
  localPorts?: boolean;
}): ILinkProvider {
  const { term, onActivate } = options;
  return {
    provideLinks(y, callback) {
      const log = logicalLineAt(term, y);
      if (!log || !log.text.includes(options.localPorts ? ":" : "://")) {
        callback(undefined);
        return;
      }
      const links: ILink[] = [];
      const pattern = options.localPorts ? DEVELOPMENT_URL : URL_CANDIDATE;
      pattern.lastIndex = 0;
      let match: RegExpExecArray | null;
      while ((match = pattern.exec(log.text)) !== null) {
        if (links.length >= MAX_LINKS_PER_LINE) break;
        const raw = match[1] ?? match[0];
        const text = raw.replace(URL_TRAILING_NOISE, "");
        let url = text;
        if (match[1]) {
          const port = Number(
            text.match(/^(?:localhost|127\.0\.0\.1|\[::1\]):(\d{1,5})(?=[/?#]|$)/i)?.[1],
          );
          if (!port || port > 65535) continue;
          url = "http://" + text;
        } else if (url.length <= "https://".length) continue;
        links.push({
          range: rangeOf(log, match.index + match[0].length - raw.length, text.length),
          text,
          decorations: { pointerCursor: true, underline: true },
          activate: (event) => {
            if (options.herdr && (event.ctrlKey || event.button !== 0)) return;
            if (holdsLinkModifier(event)) onActivate(url);
          },
        });
      }
      callback(links.length > 0 ? links : undefined);
    },
  };
}
