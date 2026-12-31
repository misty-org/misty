import type { MessageSpan } from "./messageTypes";

export type MentionSpan = Extract<MessageSpan, { type: "mention" }>;

export type TimestampStyle = "t" | "T" | "d" | "D" | "f" | "F" | "R";

export type MessageInline =
  | { type: "text"; text: string }
  | { type: "break" }
  | { type: "bold"; children: MessageInline[] }
  | { type: "italic"; children: MessageInline[] }
  | { type: "underline"; children: MessageInline[] }
  | { type: "strike"; children: MessageInline[] }
  | { type: "spoiler"; children: MessageInline[] }
  | { type: "code"; text: string }
  | { type: "timestamp"; unix: number; style: TimestampStyle }
  | { type: "link"; label: string; url: string; external: boolean; children?: MessageInline[] }
  | { type: "mention"; span: MentionSpan };

export type MessageBlock =
  | { type: "paragraph"; children: MessageInline[] }
  | { type: "heading"; level: 1 | 2 | 3; children: MessageInline[] }
  | { type: "subtext"; children: MessageInline[] }
  | { type: "quote"; blocks: MessageBlock[] }
  | { type: "list"; ordered: boolean; start?: number; items: MessageInline[][] }
  | { type: "code_block"; language?: string; code: string };

/**
 * Sentinel character used internally to keep structured `MessageSpan`s (mentions, link spans)
 * intact through block and inline parsing without colliding with user text.
 */
const PLACEHOLDER_START = "\uE000";
const PLACEHOLDER_END = "\uE001";

interface PlaceholderEntry {
  span: Exclude<MessageSpan, { type: "text" }>;
}

const ESCAPABLE = new Set(["*", "_", "~", "`", "|", "\\", "[", "]", "(", ")", "#", ">", "-"]);

const URL_RE = /^https?:\/\/[^\s<>"'`\]]+/i;
const TIMESTAMP_RE = /^<t:(\d{1,12})(?::([tTdDfFR]))?>/;
const MENTION_PLACEHOLDER_RE = /\uE000(\d+)\uE001/g;

export function formatLocalTimestamp(
  unixSeconds: number,
  style: TimestampStyle = "f",
  nowMs = Date.now(),
): string {
  const date = new Date(unixSeconds * 1000);
  if (Number.isNaN(date.getTime())) return String(unixSeconds);
  switch (style) {
    case "t":
      return new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" }).format(
        date,
      );
    case "T":
      return new Intl.DateTimeFormat(undefined, {
        hour: "numeric",
        minute: "2-digit",
        second: "2-digit",
      }).format(date);
    case "d":
      return new Intl.DateTimeFormat(undefined, {
        year: "numeric",
        month: "2-digit",
        day: "2-digit",
      }).format(date);
    case "D":
      return new Intl.DateTimeFormat(undefined, {
        year: "numeric",
        month: "long",
        day: "numeric",
      }).format(date);
    case "F":
      return new Intl.DateTimeFormat(undefined, {
        weekday: "long",
        year: "numeric",
        month: "long",
        day: "numeric",
        hour: "numeric",
        minute: "2-digit",
      }).format(date);
    case "R": {
      const diffSec = Math.round((unixSeconds * 1000 - nowMs) / 1000);
      const abs = Math.abs(diffSec);
      const rtf = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });
      if (abs < 60) return rtf.format(diffSec, "second");
      if (abs < 3600) return rtf.format(Math.round(diffSec / 60), "minute");
      if (abs < 86400) return rtf.format(Math.round(diffSec / 3600), "hour");
      if (abs < 2592000) return rtf.format(Math.round(diffSec / 86400), "day");
      if (abs < 31536000) return rtf.format(Math.round(diffSec / 2592000), "month");
      return rtf.format(Math.round(diffSec / 31536000), "year");
    }
    case "f":
    default:
      return new Intl.DateTimeFormat(undefined, {
        year: "numeric",
        month: "short",
        day: "numeric",
        hour: "numeric",
        minute: "2-digit",
      }).format(date);
  }
}

export function isSafeMessageUrl(raw: string): { ok: boolean; external: boolean; url: string } {
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 4096) return { ok: false, external: false, url: "" };
  if (trimmed.startsWith("/") && !trimmed.startsWith("//")) {
    return { ok: true, external: false, url: trimmed };
  }
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol === "https:" || parsed.protocol === "http:") {
      if (parsed.username || parsed.password) return { ok: false, external: false, url: "" };
      return { ok: true, external: true, url: trimmed };
    }
    if (parsed.protocol === "mailto:") {
      return { ok: true, external: true, url: trimmed };
    }
    return { ok: false, external: false, url: "" };
  } catch {
    return { ok: false, external: false, url: "" };
  }
}

function trimTrailingUrlPunctuation(link: string): string {
  let text = link;
  for (;;) {
    const last = text.slice(-1);
    const unbalancedParen =
      last === ")" && (text.match(/\)/g)?.length ?? 0) > (text.match(/\(/g)?.length ?? 0);
    if (!unbalancedParen && !/[.,;:!?*_~]/.test(last)) return text;
    text = text.slice(0, -1);
  }
}

function flattenSpans(spans: readonly MessageSpan[]): {
  source: string;
  placeholders: PlaceholderEntry[];
} {
  const placeholders: PlaceholderEntry[] = [];
  let source = "";
  for (const span of spans) {
    if (span.type === "text") {
      source += span.text;
    } else {
      const idx = placeholders.length;
      placeholders.push({ span });
      source += `${PLACEHOLDER_START}${idx}${PLACEHOLDER_END}`;
    }
  }
  return { source, placeholders };
}

function restoreRawText(text: string, placeholders: readonly PlaceholderEntry[]): string {
  return text.replace(MENTION_PLACEHOLDER_RE, (_, rawIndex: string) => {
    const entry = placeholders[Number(rawIndex)];
    if (!entry) return "";
    if (entry.span.type === "mention") return `@${entry.span.label}`;
    if (entry.span.type === "link") return entry.span.label || entry.span.url;
    return "";
  });
}

function findUnescaped(text: string, needle: string, from: number): number {
  let i = from;
  while (i <= text.length - needle.length) {
    if (text[i] === "\\" && i + 1 < text.length) {
      i += 2;
      continue;
    }
    if (text[i] === "`") {
      const end = findClosingBackticks(text, i);
      if (end !== -1) {
        i = end;
        continue;
      }
    }
    if (text.startsWith(needle, i)) {
      return i;
    }
    i += 1;
  }
  return -1;
}

function findClosingBackticks(text: string, start: number): number {
  let ticks = 0;
  while (start + ticks < text.length && text[start + ticks] === "`") ticks += 1;
  const delim = "`".repeat(ticks);
  let i = start + ticks;
  while (i <= text.length - ticks) {
    if (text.startsWith(delim, i) && text[i - 1] !== "`" && text[i + ticks] !== "`") {
      return i + ticks;
    }
    i += 1;
  }
  return -1;
}

function isWordChar(ch: string | undefined): boolean {
  return Boolean(ch && /[\p{L}\p{N}_]/u.test(ch));
}

function pushText(out: MessageInline[], value: string) {
  if (!value) return;
  const prev = out[out.length - 1];
  if (prev && prev.type === "text") {
    prev.text += value;
  } else {
    out.push({ type: "text", text: value });
  }
}

function parseInline(
  text: string,
  placeholders: readonly PlaceholderEntry[],
  depth = 0,
): MessageInline[] {
  const out: MessageInline[] = [];
  if (depth > 8) {
    pushText(out, restoreRawText(text, placeholders));
    return out;
  }

  let i = 0;
  while (i < text.length) {
    const ch = text[i];

    // Newline within a paragraph -> hard break
    if (ch === "\n") {
      out.push({ type: "break" });
      i += 1;
      continue;
    }

    // Structured span placeholder (mention or explicit link span)
    if (ch === PLACEHOLDER_START) {
      const end = text.indexOf(PLACEHOLDER_END, i + 1);
      if (end !== -1) {
        const entry = placeholders[Number(text.slice(i + 1, end))];
        if (entry) {
          if (entry.span.type === "mention") {
            out.push({ type: "mention", span: entry.span });
          } else if (entry.span.type === "link") {
            const safe = isSafeMessageUrl(entry.span.url);
            if (safe.ok) {
              out.push({
                type: "link",
                label: entry.span.label || safe.url,
                url: safe.url,
                external: safe.external,
              });
            } else {
              pushText(out, entry.span.label || entry.span.url);
            }
          }
        }
        i = end + 1;
        continue;
      }
    }

    // Backslash escape
    const nextChar = text[i + 1];
    if (ch === "\\" && nextChar !== undefined && ESCAPABLE.has(nextChar)) {
      pushText(out, nextChar);
      i += 2;
      continue;
    }

    // Inline code
    if (ch === "`") {
      let ticks = 0;
      while (i + ticks < text.length && text[i + ticks] === "`") ticks += 1;
      const end = findClosingBackticks(text, i);
      if (end !== -1) {
        const rawCode = restoreRawText(text.slice(i + ticks, end - ticks), placeholders);
        const trimmed =
          rawCode.length >= 2 && rawCode.startsWith(" ") && rawCode.endsWith(" ") && rawCode.trim()
            ? rawCode.slice(1, -1)
            : rawCode;
        out.push({ type: "code", text: trimmed });
        i = end;
        continue;
      }
    }

    // Spoiler: ||content||
    if (text.startsWith("||", i)) {
      const close = findUnescaped(text, "||", i + 2);
      if (close > i + 2) {
        const inner = text.slice(i + 2, close);
        out.push({ type: "spoiler", children: parseInline(inner, placeholders, depth + 1) });
        i = close + 2;
        continue;
      }
    }

    // Masked link: [label](url)
    if (ch === "[") {
      const closeBracket = findUnescaped(text, "]", i + 1);
      if (closeBracket > i + 1 && text[closeBracket + 1] === "(") {
        const closeParen = findClosingParen(text, closeBracket + 1);
        if (closeParen > closeBracket + 2) {
          const rawLabel = text.slice(i + 1, closeBracket);
          let rawUrl = restoreRawText(
            text.slice(closeBracket + 2, closeParen),
            placeholders,
          ).trim();
          if (rawUrl.startsWith("<") && rawUrl.endsWith(">")) {
            rawUrl = rawUrl.slice(1, -1).trim();
          }
          const safe = isSafeMessageUrl(rawUrl);
          if (safe.ok) {
            out.push({
              type: "link",
              label: restoreRawText(rawLabel, placeholders),
              url: safe.url,
              external: safe.external,
              children: parseInline(rawLabel, placeholders, depth + 1),
            });
            i = closeParen + 1;
            continue;
          }
        }
      }
    }

    // Local timezone timestamp: <t:1700000000:f>
    if (ch === "<" && text[i + 1] === "t" && text[i + 2] === ":") {
      const tsMatch = TIMESTAMP_RE.exec(text.slice(i));
      if (tsMatch) {
        const unix = Number(tsMatch[1]);
        const style = (tsMatch[2] as TimestampStyle | undefined) ?? "f";
        if (Number.isFinite(unix)) {
          out.push({ type: "timestamp", unix, style });
          i += tsMatch[0].length;
          continue;
        }
      }
    }

    // Bare HTTP(S) URL
    if ((ch === "h" || ch === "H") && !isWordChar(text[i - 1])) {
      const match = URL_RE.exec(text.slice(i));
      if (match) {
        const url = trimTrailingUrlPunctuation(match[0]);
        const safe = isSafeMessageUrl(url);
        if (safe.ok) {
          out.push({ type: "link", label: safe.url, url: safe.url, external: true });
          i += url.length;
          continue;
        }
      }
    }

    // Bold + italic: ***text***
    const afterTriple = text[i + 3];
    if (text.startsWith("***", i) && afterTriple && !/\s/.test(afterTriple)) {
      const close = findUnescaped(text, "***", i + 3);
      if (close > i + 3) {
        const inner = text.slice(i + 3, close);
        out.push({
          type: "bold",
          children: [{ type: "italic", children: parseInline(inner, placeholders, depth + 1) }],
        });
        i = close + 3;
        continue;
      }
    }

    // Bold: **text**
    if (text.startsWith("**", i) && text[i + 2] && text[i + 2] !== "*") {
      const close = findUnescaped(text, "**", i + 2);
      if (close > i + 2) {
        const inner = text.slice(i + 2, close);
        out.push({ type: "bold", children: parseInline(inner, placeholders, depth + 1) });
        i = close + 2;
        continue;
      }
    }

    // Underline: __text__
    if (text.startsWith("__", i) && text[i + 2] && text[i + 2] !== "_") {
      const close = findUnescaped(text, "__", i + 2);
      if (close > i + 2) {
        const inner = text.slice(i + 2, close);
        out.push({ type: "underline", children: parseInline(inner, placeholders, depth + 1) });
        i = close + 2;
        continue;
      }
    }

    // Strikethrough: ~~text~~
    if (text.startsWith("~~", i) && text[i + 2] && text[i + 2] !== "~") {
      const close = findUnescaped(text, "~~", i + 2);
      if (close > i + 2) {
        const inner = text.slice(i + 2, close);
        out.push({ type: "strike", children: parseInline(inner, placeholders, depth + 1) });
        i = close + 2;
        continue;
      }
    }

    // Italic: *text*
    if (ch === "*" && nextChar && nextChar !== "*" && !/\s/.test(nextChar)) {
      const close = findSingleDelimiter(text, "*", i + 1);
      if (close > i + 1) {
        const inner = text.slice(i + 1, close);
        out.push({ type: "italic", children: parseInline(inner, placeholders, depth + 1) });
        i = close + 1;
        continue;
      }
    }

    // Italic: _text_ (word-boundary safe so snake_case stays literal)
    if (
      ch === "_" &&
      !isWordChar(text[i - 1]) &&
      nextChar &&
      nextChar !== "_" &&
      !/\s/.test(nextChar)
    ) {
      const close = findUnderscoreClose(text, i + 1);
      if (close > i + 1) {
        const inner = text.slice(i + 1, close);
        out.push({ type: "italic", children: parseInline(inner, placeholders, depth + 1) });
        i = close + 1;
        continue;
      }
    }

    pushText(out, ch ?? "");
    i += 1;
  }

  return out;
}

function findClosingParen(text: string, openIndex: number): number {
  let depth = 0;
  for (let i = openIndex; i < text.length; i += 1) {
    const ch = text[i];
    if (ch === "\n") return -1;
    if (ch === "\\" && i + 1 < text.length) {
      i += 1;
      continue;
    }
    if (ch === "(") depth += 1;
    else if (ch === ")") {
      depth -= 1;
      if (depth === 0) return i;
    }
  }
  return -1;
}

function findSingleDelimiter(text: string, delim: string, from: number): number {
  let i = from;
  while (i < text.length) {
    if (text[i] === "\\" && i + 1 < text.length) {
      i += 2;
      continue;
    }
    if (text[i] === "`") {
      const end = findClosingBackticks(text, i);
      if (end !== -1) {
        i = end;
        continue;
      }
    }
    if (text[i] === delim) {
      // Skip double delimiters like ** inside *...*
      if (text[i + 1] === delim) {
        i += 2;
        continue;
      }
      if (!/\s/.test(text[i - 1] ?? "")) return i;
    }
    i += 1;
  }
  return -1;
}

function findUnderscoreClose(text: string, from: number): number {
  let i = from;
  while (i < text.length) {
    if (text[i] === "\\" && i + 1 < text.length) {
      i += 2;
      continue;
    }
    if (text[i] === "`") {
      const end = findClosingBackticks(text, i);
      if (end !== -1) {
        i = end;
        continue;
      }
    }
    if (text[i] === "_") {
      if (text[i + 1] === "_") {
        i += 2;
        continue;
      }
      if (!/\s/.test(text[i - 1] ?? "") && !isWordChar(text[i + 1])) return i;
    }
    i += 1;
  }
  return -1;
}

function parseLinesToBlocks(
  lines: readonly string[],
  placeholders: readonly PlaceholderEntry[],
  depth = 0,
): MessageBlock[] {
  const blocks: MessageBlock[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i] ?? "";

    // Blank line separates blocks
    if (line.trim() === "") {
      i += 1;
      continue;
    }

    // Fenced code block: ```lang ... ```
    const fenceMatch = /^```([^\s`]*)\s*$/.exec(line);
    if (fenceMatch) {
      const language = fenceMatch[1] || undefined;
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length && !/^```\s*$/.test(lines[i] ?? "")) {
        codeLines.push(restoreRawText(lines[i] ?? "", placeholders));
        i += 1;
      }
      if (i < lines.length && /^```\s*$/.test(lines[i] ?? "")) {
        i += 1;
      }
      blocks.push({ type: "code_block", language, code: codeLines.join("\n") });
      continue;
    }

    // Multiline quote: >>> ... (rest of lines)
    if (depth < 3 && /^>>>\s/.test(line)) {
      const rest = [line.slice(4), ...lines.slice(i + 1)];
      blocks.push({
        type: "quote",
        blocks: parseLinesToBlocks(rest, placeholders, depth + 1),
      });
      break;
    }

    // Single-line / consecutive blockquotes: > ...
    if (depth < 3 && /^>(?:\s|$)/.test(line)) {
      const quoteLines: string[] = [];
      while (i < lines.length && /^>(?:\s|$)/.test(lines[i] ?? "")) {
        quoteLines.push((lines[i] ?? "").replace(/^>\s?/, ""));
        i += 1;
      }
      blocks.push({
        type: "quote",
        blocks: parseLinesToBlocks(quoteLines, placeholders, depth + 1),
      });
      continue;
    }

    // Subtext: -# ...
    if (/^-#\s+\S/.test(line)) {
      blocks.push({
        type: "subtext",
        children: parseInline(line.replace(/^-#\s+/, ""), placeholders),
      });
      i += 1;
      continue;
    }

    // Heading: #, ##, ###
    const headingMatch = /^(#{1,3})\s+(.+)$/.exec(line);
    if (headingMatch && headingMatch[1] && headingMatch[2] !== undefined) {
      blocks.push({
        type: "heading",
        level: headingMatch[1].length as 1 | 2 | 3,
        children: parseInline(headingMatch[2], placeholders),
      });
      i += 1;
      continue;
    }

    // Unordered list: - item or * item
    if (/^\s*[-*]\s+\S/.test(line)) {
      const items: MessageInline[][] = [];
      while (i < lines.length && /^\s*[-*]\s+\S/.test(lines[i] ?? "")) {
        items.push(parseInline((lines[i] ?? "").replace(/^\s*[-*]\s+/, ""), placeholders));
        i += 1;
      }
      blocks.push({ type: "list", ordered: false, items });
      continue;
    }

    // Ordered list: 1. item
    const orderedMatch = /^\s*(\d+)\.\s+\S/.exec(line);
    if (orderedMatch) {
      const start = Number(orderedMatch[1]);
      const items: MessageInline[][] = [];
      while (i < lines.length && /^\s*\d+\.\s+\S/.test(lines[i] ?? "")) {
        items.push(parseInline((lines[i] ?? "").replace(/^\s*\d+\.\s+/, ""), placeholders));
        i += 1;
      }
      blocks.push({ type: "list", ordered: true, start, items });
      continue;
    }

    // Paragraph: collect lines until blank line or next block opener
    const paraLines: string[] = [];
    while (i < lines.length) {
      const current = lines[i] ?? "";
      if (
        current.trim() === "" ||
        /^```/.test(current) ||
        (depth < 3 && (/^>>>\s/.test(current) || /^>(?:\s|$)/.test(current))) ||
        /^-#\s+\S/.test(current) ||
        /^#{1,3}\s+\S/.test(current) ||
        /^\s*[-*]\s+\S/.test(current) ||
        /^\s*\d+\.\s+\S/.test(current)
      ) {
        break;
      }
      paraLines.push(current);
      i += 1;
    }
    if (paraLines.length > 0) {
      blocks.push({
        type: "paragraph",
        children: parseInline(paraLines.join("\n"), placeholders),
      });
    } else {
      // Defensive fallback to guarantee forward progress
      blocks.push({ type: "paragraph", children: parseInline(line, placeholders) });
      i += 1;
    }
  }

  return blocks;
}

/**
 * Parses a message's spans into structured rich blocks (headings, subtext, quotes, lists,
 * fenced code blocks, and formatted inline nodes including clickable URLs and spoilers).
 * Never parses or emits raw HTML.
 */
export function parseMessageBlocks(spans: readonly MessageSpan[]): MessageBlock[] {
  if (!spans.length) return [];
  const { source, placeholders } = flattenSpans(spans);
  const normalized = source.replace(/\r\n?/g, "\n");
  if (!normalized) return [];
  return parseLinesToBlocks(normalized.split("\n"), placeholders);
}

/** Replaces `||spoiler||` text outside code spans/blocks and escapes with `[spoiler]`. */
export function redactSpoilers(text: string): string {
  let out = "";
  let i = 0;
  let inFence = false;
  while (i < text.length) {
    if (text.startsWith("```", i)) {
      inFence = !inFence;
      out += "```";
      i += 3;
      continue;
    }
    if (inFence) {
      out += text[i];
      i += 1;
      continue;
    }
    if (text[i] === "\\" && i + 1 < text.length) {
      out += text.slice(i, i + 2);
      i += 2;
      continue;
    }
    if (text[i] === "`") {
      const end = findClosingBackticks(text, i);
      if (end !== -1) {
        out += text.slice(i, end);
        i = end;
        continue;
      }
    }
    if (text.startsWith("||", i)) {
      const close = findUnescaped(text, "||", i + 2);
      if (close > i + 2) {
        out += "[spoiler]";
        i = close + 2;
        continue;
      }
    }
    out += text[i];
    i += 1;
  }
  return out;
}

function inlinesToPreview(nodes: readonly MessageInline[], hideSpoilers: boolean): string {
  let out = "";
  for (const node of nodes) {
    switch (node.type) {
      case "text":
        out += node.text;
        break;
      case "break":
        out += " ";
        break;
      case "code":
        out += node.text;
        break;
      case "timestamp":
        out += formatLocalTimestamp(node.unix, node.style);
        break;
      case "mention":
        out += `@${node.span.label}`;
        break;
      case "link":
        out += node.children ? inlinesToPreview(node.children, hideSpoilers) : node.label;
        break;
      case "spoiler":
        out += hideSpoilers ? "[spoiler]" : inlinesToPreview(node.children, false);
        break;
      case "bold":
      case "italic":
      case "underline":
      case "strike":
        out += inlinesToPreview(node.children, hideSpoilers);
        break;
    }
  }
  return out;
}

function blocksToPreview(blocks: readonly MessageBlock[], hideSpoilers: boolean): string {
  const parts: string[] = [];
  for (const block of blocks) {
    switch (block.type) {
      case "paragraph":
      case "heading":
      case "subtext":
        parts.push(inlinesToPreview(block.children, hideSpoilers));
        break;
      case "quote":
        parts.push(blocksToPreview(block.blocks, hideSpoilers));
        break;
      case "list":
        parts.push(block.items.map((item) => inlinesToPreview(item, hideSpoilers)).join(" "));
        break;
      case "code_block":
        parts.push(block.code);
        break;
    }
  }
  return parts.join(" ");
}

/**
 * Produces a single-line plain preview of a message for notifications, reply quotes and inbox rows.
 * Spoiled text is redacted by default so alerts never leak spoilers.
 */
export function messagePlainPreview(
  spans: readonly MessageSpan[],
  options?: { hideSpoilers?: boolean },
): string {
  const hideSpoilers = options?.hideSpoilers ?? true;
  const blocks = parseMessageBlocks(spans);
  return blocksToPreview(blocks, hideSpoilers).replace(/\s+/g, " ").trim();
}

function collectLinksFromInlines(nodes: readonly MessageInline[], out: string[]) {
  for (const node of nodes) {
    if (node.type === "spoiler") continue;
    if (node.type === "link" && node.external) {
      out.push(node.url);
    } else if (
      node.type === "bold" ||
      node.type === "italic" ||
      node.type === "underline" ||
      node.type === "strike"
    ) {
      collectLinksFromInlines(node.children, out);
    }
  }
}

function collectLinksFromBlocks(blocks: readonly MessageBlock[], out: string[]) {
  for (const block of blocks) {
    if (block.type === "code_block") continue;
    if (block.type === "quote") {
      collectLinksFromBlocks(block.blocks, out);
    } else if (block.type === "list") {
      for (const item of block.items) collectLinksFromInlines(item, out);
    } else {
      collectLinksFromInlines(block.children, out);
    }
  }
}

/** Returns public URLs from a message, ignoring code blocks and hidden spoilers. */
export function messagePreviewLinkText(spans: readonly MessageSpan[]): string {
  const urls: string[] = [];
  collectLinksFromBlocks(parseMessageBlocks(spans), urls);
  return urls.join(" ");
}

export interface ParsedMessageLink {
  spaceId: string;
  conversationId: string;
  messageId: string;
  url: string;
}

const MESSAGE_LINK_RE = /\/spaces\/([^/?#\s]+)\/social\/misty\?([^\s)]+)/g;

/** Extracts internal Misty message links from a message's text/link spans (ignoring code blocks and spoilers). */
export function extractMessageLinks(spans: readonly MessageSpan[]): ParsedMessageLink[] {
  const out: ParsedMessageLink[] = [];
  const seen = new Set<string>();
  const scanUrl = (raw: string) => {
    MESSAGE_LINK_RE.lastIndex = 0;
    let match: RegExpExecArray | null;
    while ((match = MESSAGE_LINK_RE.exec(raw)) !== null) {
      const spaceId = decodeURIComponent(match[1] ?? "");
      const qs = new URLSearchParams(match[2] ?? "");
      const messageId = qs.get("message") ?? "";
      const conversationId = qs.get("conversation") ?? "";
      if (!spaceId || !messageId) continue;
      const key = `${spaceId}:${messageId}`;
      if (seen.has(key)) continue;
      seen.add(key);
      out.push({ spaceId, conversationId, messageId, url: match[0] });
    }
  };
  const walkInlines = (nodes: readonly MessageInline[]) => {
    for (const node of nodes) {
      if (node.type === "spoiler" || node.type === "code") continue;
      if (node.type === "link") scanUrl(node.url);
      else if (node.type === "text") scanUrl(node.text);
      else if (
        node.type === "bold" ||
        node.type === "italic" ||
        node.type === "underline" ||
        node.type === "strike"
      )
        walkInlines(node.children);
    }
  };
  const walkBlocks = (blocks: readonly MessageBlock[]) => {
    for (const block of blocks) {
      if (block.type === "code_block") continue;
      if (block.type === "quote") walkBlocks(block.blocks);
      else if (block.type === "list") {
        for (const item of block.items) walkInlines(item);
      } else walkInlines(block.children);
    }
  };
  walkBlocks(parseMessageBlocks(spans));
  return out.slice(0, 3);
}
