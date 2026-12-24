/**
 * Line-based 3-way merge for combining unsaved typing (`local`) with a change on disk (`incoming`)
 * relative to their common ancestor (`base`).
 *
 * A clean result never depends on how repeated lines happen to be paired up: only lines that every
 * shortest comparison pairs the same way count as unchanged. Changes that overlap, touch, or sit
 * inside lines that could be paired in more than one way return `{ kind: "conflict" }`, so the
 * caller opens the conflict view and nothing is lost quietly.
 */

export interface MergeConflictRange {
  baseStart: number;
  baseEnd: number;
  localLines: string[];
  incomingLines: string[];
}

export type ThreeWayMergeResult =
  | {
      kind: "clean";
      merged: string;
      localChanged: boolean;
      incomingChanged: boolean;
    }
  | {
      kind: "conflict";
      conflicts: MergeConflictRange[];
    };

/** Replaces base lines `[baseStart, baseEnd)` with `[start, end)` of the other text. */
interface Hunk {
  baseStart: number;
  baseEnd: number;
  start: number;
  end: number;
}

/** Most pairs of lines compared one by one. Larger stretches are split at lines that appear once. */
const MOST_PAIRS = 4_000_000;

const plain = (text: string) => text.replace(/\r\n/g, "\n");
const usesCrlf = (text: string) => text.includes("\r\n") && !/(^|[^\r])\n/.test(text);

/** Lines with their line break, so a missing final line break is a difference like any other. */
function splitLines(text: string): string[] {
  const lines: string[] = [];
  let from = 0;
  while (from < text.length) {
    const at = text.indexOf("\n", from);
    const to = at < 0 ? text.length : at + 1;
    lines.push(text.slice(from, to));
    from = to;
  }
  return lines;
}

/** Gives every distinct line a number, so comparing lines is comparing numbers. */
function numberLines(...texts: readonly (readonly string[])[]): Int32Array[] {
  const known = new Map<string, number>();
  return texts.map((lines) => {
    const ids = new Int32Array(lines.length);
    for (let i = 0; i < lines.length; i++) {
      let id = known.get(lines[i]!);
      if (id === undefined) {
        id = known.size;
        known.set(lines[i]!, id);
      }
      ids[i] = id;
    }
    return ids;
  });
}

interface Region {
  aStart: number;
  aEnd: number;
  bStart: number;
  bEnd: number;
}

/**
 * Pairs of lines that every longest common subsequence of the region contains. `undefined` when the
 * region is too large to compare.
 */
function certainPairs(
  a: Int32Array,
  b: Int32Array,
  region: Region,
): [number, number][] | undefined {
  const n = region.aEnd - region.aStart;
  const m = region.bEnd - region.bStart;
  if (!n || !m) return [];
  if (n * m > MOST_PAIRS) return undefined;
  const cols = m + 1;
  const before = new Int32Array((n + 1) * cols);
  const after = new Int32Array((n + 1) * cols);
  const at = (i: number) => a[region.aStart + i]!;
  const bt = (j: number) => b[region.bStart + j]!;
  for (let i = 1; i <= n; i++)
    for (let j = 1; j <= m; j++)
      before[i * cols + j] =
        at(i - 1) === bt(j - 1)
          ? before[(i - 1) * cols + j - 1]! + 1
          : Math.max(before[(i - 1) * cols + j]!, before[i * cols + j - 1]!);
  for (let i = n - 1; i >= 0; i--)
    for (let j = m - 1; j >= 0; j--)
      after[i * cols + j] =
        at(i) === bt(j)
          ? after[(i + 1) * cols + j + 1]! + 1
          : Math.max(after[(i + 1) * cols + j]!, after[i * cols + j + 1]!);
  const longest = after[0]!;
  // The k-th pair is certain when only one pair can be k-th.
  const pairs: ([number, number] | null | undefined)[] = new Array(longest);
  for (let i = 0; i < n; i++)
    for (let j = 0; j < m; j++) {
      if (at(i) !== bt(j)) continue;
      const rank = before[i * cols + j]!;
      if (rank + 1 + after[(i + 1) * cols + j + 1]! !== longest) continue;
      pairs[rank] = pairs[rank] === undefined ? [region.aStart + i, region.bStart + j] : null;
    }
  return pairs.filter((pair): pair is [number, number] => !!pair);
}

function sameLines(a: Int32Array, b: Int32Array, region: Region): boolean {
  const count = region.aEnd - region.aStart;
  if (count !== region.bEnd - region.bStart) return false;
  for (let k = 0; k < count; k++) if (a[region.aStart + k] !== b[region.bStart + k]) return false;
  return true;
}

/** Lines that appear exactly once on both sides and never cross another such line. */
function singleLinePairs(a: Int32Array, b: Int32Array, region: Region): [number, number][] {
  const once = (ids: Int32Array, from: number, to: number) => {
    const places = new Map<number, number>();
    for (let i = from; i < to; i++) places.set(ids[i]!, places.has(ids[i]!) ? -1 : i);
    return places;
  };
  const inA = once(a, region.aStart, region.aEnd);
  const inB = once(b, region.bStart, region.bEnd);
  const pairs: [number, number][] = [];
  for (let i = region.aStart; i < region.aEnd; i++) {
    if (inA.get(a[i]!) !== i) continue;
    const j = inB.get(a[i]!);
    if (j !== undefined && j >= 0) pairs.push([i, j]);
  }
  const lowestAfter = new Array<number>(pairs.length + 1).fill(Number.MAX_SAFE_INTEGER);
  for (let k = pairs.length - 1; k >= 0; k--)
    lowestAfter[k] = Math.min(lowestAfter[k + 1]!, pairs[k]![1]);
  const kept: [number, number][] = [];
  let highest = -1;
  pairs.forEach((pair, k) => {
    if (pair[1] > highest && lowestAfter[k + 1]! > pair[1]) kept.push(pair);
    highest = Math.max(highest, pair[1]);
  });
  return kept;
}

/** The changes from `a` to `b`, each as wide as the lines whose pairing is uncertain. */
function findHunks(a: Int32Array, b: Int32Array): Hunk[] {
  const shortest = Math.min(a.length, b.length);
  let prefix = 0;
  while (prefix < shortest && a[prefix] === b[prefix]) prefix++;
  if (prefix === a.length && prefix === b.length) return [];
  let suffix = 0;
  while (suffix < shortest - prefix && a[a.length - 1 - suffix] === b[b.length - 1 - suffix])
    suffix++;

  // Equal lines right beside a change may be part of it when they repeat. Look further out until the
  // outermost line on each side is certain.
  let pairs: [number, number][] | undefined;
  let region: Region;
  let above = 4;
  let below = 4;
  for (;;) {
    const top = Math.max(0, prefix - above);
    const bottom = Math.max(0, suffix - below);
    region = { aStart: top, aEnd: a.length - bottom, bStart: top, bEnd: b.length - bottom };
    pairs = certainPairs(a, b, region);
    if (!pairs) break;
    const first = pairs[0];
    const last = pairs[pairs.length - 1];
    const topDone = top === 0 || (first?.[0] === top && first[1] === top);
    const bottomDone =
      bottom === 0 || (last?.[0] === region.aEnd - 1 && last[1] === region.bEnd - 1);
    if (topDone && bottomDone) break;
    if (!topDone) above *= 2;
    if (!bottomDone) below *= 2;
  }
  if (!pairs) {
    region = { aStart: 0, aEnd: a.length, bStart: 0, bEnd: b.length };
    const singles = singleLinePairs(a, b, region);
    pairs = [];
    let aFrom = 0;
    let bFrom = 0;
    for (const [i, j] of [...singles, [a.length, b.length] as [number, number]]) {
      const between = { aStart: aFrom, aEnd: i, bStart: bFrom, bEnd: j };
      if (sameLines(a, b, between))
        for (let k = 0; aFrom + k < i; k++) pairs.push([aFrom + k, bFrom + k]);
      else for (const pair of certainPairs(a, b, between) ?? []) pairs.push(pair);
      if (i < a.length) pairs.push([i, j]);
      aFrom = i + 1;
      bFrom = j + 1;
    }
  }

  const hunks: Hunk[] = [];
  let baseStart = region.aStart;
  let start = region.bStart;
  const close = (baseEnd: number, end: number) => {
    if (baseEnd > baseStart || end > start) hunks.push({ baseStart, baseEnd, start, end });
  };
  for (const [i, j] of pairs) {
    close(i, j);
    baseStart = i + 1;
    start = j + 1;
  }
  close(region.aEnd, region.bEnd);
  return hunks;
}

type Piece =
  | { kind: "same" | "local" | "incoming"; lines: string[] }
  | ({ kind: "conflict" } & MergeConflictRange);

/**
 * Walks both sets of changes in order. With `touching`, changes right next to each other count as
 * overlapping, which is what a merge needs; without it only shared lines do.
 */
function mergePieces(
  base: readonly string[],
  local: readonly string[],
  incoming: readonly string[],
  touching: boolean,
): Piece[] {
  const [baseIds, localIds, incomingIds] = numberLines(base, local, incoming);
  const mine = findHunks(baseIds!, localIds!);
  const theirs = findHunks(baseIds!, incomingIds!);
  const isBefore = (x: Hunk, y: Hunk) =>
    touching
      ? x.baseEnd < y.baseStart
      : x.baseEnd <= y.baseStart && !(x.baseStart === y.baseStart && x.baseEnd === y.baseEnd);
  const pieces: Piece[] = [];
  let at = 0;
  let m = 0;
  let t = 0;
  const same = (to: number) => {
    if (to > at) pieces.push({ kind: "same", lines: base.slice(at, to) });
  };
  while (m < mine.length || t < theirs.length) {
    const mineNext = mine[m];
    const theirsNext = theirs[t];
    if (mineNext && (!theirsNext || isBefore(mineNext, theirsNext))) {
      same(mineNext.baseStart);
      pieces.push({ kind: "local", lines: local.slice(mineNext.start, mineNext.end) });
      at = mineNext.baseEnd;
      m++;
      continue;
    }
    if (theirsNext && (!mineNext || isBefore(theirsNext, mineNext))) {
      same(theirsNext.baseStart);
      pieces.push({ kind: "incoming", lines: incoming.slice(theirsNext.start, theirsNext.end) });
      at = theirsNext.baseEnd;
      t++;
      continue;
    }
    // Take in everything that overlaps, on either side.
    const baseStart = Math.min(mineNext!.baseStart, theirsNext!.baseStart);
    let baseEnd = Math.max(mineNext!.baseEnd, theirsNext!.baseEnd);
    const mineFrom = m++;
    const theirsFrom = t++;
    const joins = (hunk: Hunk | undefined) =>
      !!hunk && (touching ? hunk.baseStart <= baseEnd : hunk.baseStart < baseEnd);
    for (;;) {
      if (joins(mine[m])) baseEnd = Math.max(baseEnd, mine[m++]!.baseEnd);
      else if (joins(theirs[t])) baseEnd = Math.max(baseEnd, theirs[t++]!.baseEnd);
      else break;
    }
    const side = (lines: readonly string[], hunks: Hunk[], from: number, to: number) => {
      const first = hunks[from]!;
      const last = hunks[to - 1]!;
      return lines.slice(
        first.start - (first.baseStart - baseStart),
        last.end + (baseEnd - last.baseEnd),
      );
    };
    const localLines = side(local, mine, mineFrom, m);
    const incomingLines = side(incoming, theirs, theirsFrom, t);
    same(baseStart);
    pieces.push(
      localLines.length === incomingLines.length &&
        localLines.every((line, index) => line === incomingLines[index])
        ? { kind: "local", lines: localLines }
        : { kind: "conflict", baseStart, baseEnd, localLines, incomingLines },
    );
    at = baseEnd;
  }
  same(base.length);
  return pieces;
}

export function mergeTextThreeWay(
  baseText: string,
  localText: string,
  incomingText: string,
): ThreeWayMergeResult {
  const base = plain(baseText);
  const local = plain(localText);
  const incoming = plain(incomingText);
  const localChanged = local !== base;
  const incomingChanged = incoming !== base;
  const clean = (merged: string): ThreeWayMergeResult => ({
    kind: "clean",
    merged,
    localChanged,
    incomingChanged,
  });
  if (local === incoming || !incomingChanged) return clean(localText);
  if (!localChanged) return clean(incomingText);

  const pieces = mergePieces(splitLines(base), splitLines(local), splitLines(incoming), true);
  const withoutBreaks = (lines: string[]) => lines.map((line) => line.replace(/\n$/, ""));
  const conflicts = pieces.flatMap((piece) =>
    piece.kind === "conflict"
      ? [
          {
            baseStart: piece.baseStart,
            baseEnd: piece.baseEnd,
            localLines: withoutBreaks(piece.localLines),
            incomingLines: withoutBreaks(piece.incomingLines),
          },
        ]
      : [],
  );
  if (conflicts.length) return { kind: "conflict", conflicts };
  const merged = pieces
    .map((piece) => (piece.kind === "conflict" ? "" : piece.lines.join("")))
    .join("");
  return clean(usesCrlf(baseText) ? merged.replace(/\n/g, "\r\n") : merged);
}

/**
 * Carries the change `previous` → `next` over to `text`, a version of `previous` that lacks some
 * edits. Where the change falls on those same lines, `text` stays as it is.
 */
export function carryChange(text: string, previous: string, next: string): string {
  if (previous === next || text === next) return text;
  if (text === previous) return next;
  const pieces = mergePieces(splitLines(previous), splitLines(text), splitLines(next), false);
  return pieces
    .flatMap((piece) => {
      if (piece.kind !== "conflict") return piece.lines;
      // Both only add lines at one place, so both belong there.
      return piece.baseStart === piece.baseEnd
        ? [...piece.localLines, ...piece.incomingLines]
        : piece.localLines;
    })
    .join("");
}

/** How many separate changes there are between two texts. */
export function countChanges(before: string, after: string): number {
  if (before === after) return 0;
  const [a, b] = numberLines(splitLines(before), splitLines(after));
  return findHunks(a!, b!).length;
}

/** The lines to replace to get from one text to the other, by their place in `before`. */
export function lineChanges(
  before: string,
  after: string,
): { from: number; to: number; insert: string }[] {
  if (before === after) return [];
  const [lines, next] = [splitLines(before), splitLines(after)];
  const [a, b] = numberLines(lines, next);
  const starts = [0];
  for (const line of lines) starts.push(starts[starts.length - 1]! + line.length);
  return findHunks(a!, b!).map((hunk) => ({
    from: starts[hunk.baseStart]!,
    to: starts[hunk.baseEnd]!,
    insert: next.slice(hunk.start, hunk.end).join(""),
  }));
}
