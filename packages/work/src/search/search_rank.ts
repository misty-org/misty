export interface Part {
  text: string;
  marked: boolean;
}

export function fold(text: string): string {
  let out = "";
  for (const char of text.toLocaleLowerCase()) {
    const plain = char.normalize("NFD").replace(/\p{M}+/gu, "");
    out += plain.length === char.length ? plain : char;
  }
  return out;
}

function queryWords(query: string): string[] {
  return fold(query).split(/\s+/).filter(Boolean);
}

const tokenPattern = /[\p{L}\p{N}]+/gu;

function tokens(text: string): { word: string; at: number }[] {
  return [...text.matchAll(tokenPattern)].map((match) => ({ word: match[0], at: match.index }));
}

export function within(a: string, b: string, limit: number): boolean {
  if (Math.abs(a.length - b.length) > limit) return false;
  let before = Array.from({ length: b.length + 1 }, (_, j) => j);
  let previous: number[] = [];
  for (let i = 1; i <= a.length; i++) {
    const row = [i];
    let best = i;
    for (let j = 1; j <= b.length; j++) {
      const cost = a[i - 1] === b[j - 1] ? 0 : 1;
      let value = Math.min(before[j]! + 1, row[j - 1]! + 1, before[j - 1]! + cost);
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1])
        value = Math.min(value, previous[j - 2]! + 1);
      row.push(value);
      best = Math.min(best, value);
    }
    if (best > limit) return false;
    previous = before;
    before = row;
  }
  return before[b.length]! <= limit;
}

const slips = (word: string) => (word.length >= 8 ? 2 : word.length >= 4 ? 1 : 0);

function looseMeets(word: string, token: string): boolean {
  const limit = slips(word);
  if (!limit) return false;
  return within(word, token, limit) || within(word, token.slice(0, word.length), limit);
}

const wordChar = /[\p{L}\p{N}]/u;

function humpStarts(text: string): number[] {
  const starts: number[] = [];
  for (let i = 0; i < text.length; i++) {
    const char = text[i]!;
    if (!wordChar.test(char)) continue;
    const before = text[i - 1];
    if (!before || !wordChar.test(before) || (/\p{Ll}/u.test(before) && /\p{Lu}/u.test(char)))
      starts.push(i);
  }
  return starts;
}

export function initials(text: string): string {
  return fold(
    humpStarts(text)
      .map((at) => text[at])
      .join(""),
  );
}

function inOrder(word: string, text: string, starts: number[]): boolean {
  if (word.length < 2 || !starts.length) return false;
  for (const start of starts) {
    if (text[start] !== word[0]) continue;
    let at = start + 1;
    let found = true;
    for (const char of word.slice(1)) {
      const next = text.indexOf(char, at);
      if (next < 0 || next - at > 6) {
        found = false;
        break;
      }
      at = next + 1;
    }
    if (found) return true;
  }
  return false;
}

function wordScore(
  text: string,
  words: { word: string; at: number }[],
  word: string,
  acronym: string,
): number {
  if (text.startsWith(word)) return 10;
  if (words.some((token) => token.word === word)) return 8;
  if (word.length >= 2 && acronym.startsWith(word)) return 7;
  if (words.some((token) => token.word.startsWith(word))) return 6;
  if (text.includes(word)) return 4;
  if (
    inOrder(
      word,
      text,
      words.map((token) => token.at),
    )
  )
    return 3;
  if (words.some((token) => looseMeets(word, token.word))) return 2;
  return 0;
}

export function matchScore(text: string, query: string): number {
  const words = queryWords(query);
  if (!words.length) return 1;
  const folded = fold(text);
  const found = tokens(folded);
  const acronym = initials(text);
  let total = 0;
  for (const word of words) {
    const score = wordScore(folded, found, word, acronym);
    if (!score) return 0;
    total += score;
  }
  const phrase = words.length > 1 && folded.includes(words.join(" ")) ? 4 : 0;
  return total / words.length + phrase;
}

export function fieldScore(query: string, title: string, ...rest: (string | undefined)[]) {
  const head = matchScore(title, query);
  const body = rest.filter(Boolean).join(" ");
  const all = body ? matchScore(`${title} ${body}`, query) * 0.6 : 0;
  return Math.max(head, all);
}

function ranges(text: string, query: string): [number, number][] {
  const words = queryWords(query);
  const folded = fold(text);
  const found: [number, number][] = [];
  for (const word of words) {
    let from = folded.indexOf(word);
    let hit = from >= 0;
    while (from >= 0) {
      found.push([from, from + word.length]);
      from = folded.indexOf(word, from + word.length);
    }
    if (hit) continue;
    const heads = humpStarts(text);
    if (word.length >= 2 && initials(text).startsWith(word)) {
      for (const at of heads.slice(0, word.length)) found.push([at, at + 1]);
      continue;
    }
    for (const token of tokens(folded))
      if (looseMeets(word, token.word)) {
        found.push([token.at, token.at + token.word.length]);
        hit = true;
      }
  }
  found.sort((a, b) => a[0] - b[0]);
  const merged: [number, number][] = [];
  for (const range of found) {
    const last = merged[merged.length - 1];
    if (last && range[0] <= last[1]) last[1] = Math.max(last[1], range[1]);
    else merged.push([...range]);
  }
  return merged;
}

export function markParts(text: string, query: string): Part[] {
  const parts: Part[] = [];
  let at = 0;
  for (const [start, end] of ranges(text, query)) {
    if (start > at) parts.push({ text: text.slice(at, start), marked: false });
    parts.push({ text: text.slice(start, end), marked: true });
    at = end;
  }
  if (at < text.length) parts.push({ text: text.slice(at), marked: false });
  return parts;
}

export function excerpt(text: string, query: string, size = 120): Part[] {
  const flat = text.replace(/\s+/g, " ").trim();
  if (!flat) return [];
  const first = ranges(flat, query)[0]?.[0] ?? 0;
  let start = Math.max(0, first - Math.floor(size / 3));
  if (start > 0) {
    const space = flat.indexOf(" ", start);
    if (space >= 0 && space < first) start = space + 1;
  }
  const end = Math.min(flat.length, start + size);
  const cut = `${start > 0 ? "…" : ""}${flat.slice(start, end)}${end < flat.length ? "…" : ""}`;
  return markParts(cut, query);
}

export interface Use {
  count: number;
  last: number;
  typed?: string[];
}

export type Uses = Record<string, Use>;
const keptUses = 300;

/** What was opened from the search counts for the next one, most for the words it was found with. */
export function noteUse(uses: Uses, id: string, typed = "", now = Date.now()): Uses {
  const words = fold(typed.trim());
  const earlier = uses[id]?.typed ?? [];
  const recent = words ? [words, ...earlier.filter((one) => one !== words)].slice(0, 6) : earlier;
  const next: Uses = {
    ...uses,
    [id]: {
      count: (uses[id]?.count ?? 0) + 1,
      last: now,
      ...(recent.length ? { typed: recent } : {}),
    },
  };
  const all = Object.entries(next);
  if (all.length <= keptUses) return next;
  return Object.fromEntries(all.sort(([, a], [, b]) => b.last - a.last).slice(0, keptUses));
}

export function frecency(use: Use | undefined, now = Date.now()): number {
  if (!use) return 0;
  const days = Math.max(0, (now - use.last) / 86_400_000);
  return Math.log2(1 + use.count) * 2 * (0.4 + 0.6 / (1 + days / 7));
}

export function learned(use: Use | undefined, query: string): number {
  const typed = fold(query.trim());
  if (!use?.typed?.length || !typed) return 0;
  if (use.typed.includes(typed)) return 8;
  return use.typed.some((earlier) => earlier.startsWith(typed)) ? 5 : 0;
}

export function rank(input: {
  match: number;
  weight?: number;
  updatedAt?: string;
  use?: Use;
  query?: string;
  now?: number;
}): number {
  const now = input.now ?? Date.now();
  const at = input.updatedAt ? Date.parse(input.updatedAt) : NaN;
  const days = Number.isNaN(at) ? Infinity : Math.max(0, (now - at) / 86_400_000);
  const recent = days === Infinity ? 0 : 3 / (1 + days / 7);
  return (
    input.match * (input.weight ?? 1) +
    recent +
    frecency(input.use, now) +
    learned(input.use, input.query ?? "")
  );
}
