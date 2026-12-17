// Adapted from Herdr src/client/shell/copy_mode.rs and src/copy_mode.rs
// (Apache-2.0, fc0f99a5). Textarea selection offsets are UTF-16, not terminal cells.
import type { IBuffer } from "@xterm/xterm";

export type Anchor = { offset: number; linewise: boolean };

export function lineStart(text: string, at: number) {
  return at <= 0 ? 0 : text.lastIndexOf("\n", at - 1) + 1;
}

function lineEnd(text: string, at: number) {
  const end = text.indexOf("\n", at);
  return end < 0 ? text.length : end;
}

function startOfPoint(text: string, at: number) {
  return /[\uDC00-\uDFFF]/.test(text.charAt(at)) ? Math.max(0, at - 1) : at;
}

function nextPoint(text: string, at: number) {
  return Math.min(text.length, at + ((text.codePointAt(at) ?? 0) > 0xffff ? 2 : 1));
}

export function copyRange(text: string, anchor: Anchor, cursor: number): [number, number] {
  const a = Math.min(anchor.offset, cursor);
  const b = Math.max(anchor.offset, cursor);
  return anchor.linewise ? [lineStart(text, a), lineEnd(text, b)] : [a, nextPoint(text, b)];
}

export function searchOffsets(text: string, query: string) {
  const offsets: number[] = [];
  if (query) {
    for (let i = text.indexOf(query); i !== -1; i = text.indexOf(query, i + query.length)) {
      offsets.push(i);
    }
  }
  return offsets;
}

function wordMotion(text: string, at: number, key: string) {
  const words = key === key.toUpperCase() ? /\S+/gu : /[\p{L}\p{N}_]+|[^\s\p{L}\p{N}_]+/gu;
  let previous = at;
  for (const match of text.matchAll(words)) {
    const start = match.index;
    const end = startOfPoint(text, start + match[0].length - 1);
    switch (key.toLowerCase()) {
      case "b":
        if (start >= at) return previous;
        previous = start;
        break;
      case "w":
        if (start > at) return start;
        break;
      case "e":
        if (end > at) return end;
    }
  }
  return previous;
}

export function moveCursor(text: string, at: number, key: string, rows: number): number | null {
  let start = lineStart(text, at);
  let end = lineEnd(text, at);
  const last = () => startOfPoint(text, Math.max(start, end - 1));
  switch (key) {
    case "ArrowLeft":
    case "h":
      return startOfPoint(text, Math.max(start, at - 1));
    case "ArrowRight":
    case "l":
      return Math.min(last(), nextPoint(text, at));
    case "Home":
    case "0":
      return start;
    case "End":
    case "$":
      return last();
    case "^":
      return start + Math.max(0, text.slice(start, end).search(/\S/));
    case "g":
      return 0;
    case "G":
      return lineStart(text, text.length);
    case "w":
    case "W":
    case "b":
    case "B":
    case "e":
    case "E":
      return wordMotion(text, at, key);
    case "{":
    case "}": {
      const forward = key === "}";
      let blank = true;
      while (forward ? end < text.length : start > 0) {
        start = forward ? end + 1 : lineStart(text, start - 1);
        end = lineEnd(text, start);
        const empty = !text.slice(start, end).trim();
        if (empty && !blank) break;
        blank = empty;
      }
      return start;
    }
  }
  const page = Math.max(1, rows - 2);
  const half = Math.max(1, Math.floor(rows / 2));
  const delta = new Map([
    ["k", -1],
    ["ArrowUp", -1],
    ["j", 1],
    ["ArrowDown", 1],
    ["PageUp", -page],
    ["Ctrl+b", -page],
    ["PageDown", page],
    ["Ctrl+f", page],
    ["Ctrl+u", -half],
    ["Ctrl+d", half],
  ]).get(key);
  if (!delta) return null;
  const col = at - start;
  for (let i = 0; i < Math.abs(delta); i++) {
    if (delta > 0) {
      if (end === text.length) break;
      start = end + 1;
      end = lineEnd(text, start);
    } else {
      if (!start) break;
      end = start - 1;
      start = lineStart(text, end);
    }
  }
  return startOfPoint(text, Math.min(start + col, last()));
}

export function visibleScrollback(buffer: IBuffer) {
  let text = "";
  for (let i = 0; i < buffer.length; i++) {
    const line = buffer.getLine(i);
    if (!line) continue;
    if (i && !line.isWrapped) text += "\n";
    text += line.translateToString(true);
  }
  return text;
}
