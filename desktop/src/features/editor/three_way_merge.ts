/**
 * Pure line-based 3-way merge for combining unsaved user typing (`local`) with external/agent
 * disk writes (`incoming`) relative to their common ancestor (`base`).
 *
 * Non-overlapping edits (and identical overlapping edits) merge cleanly. Any overlapping edit
 * region where `local` and `incoming` produce different content returns `{ kind: "conflict" }`
 * so the caller opens the existing conflict resolution view without silently losing typing.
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

interface LineEdit {
  baseStart: number;
  baseEnd: number;
  replacement: string[];
}

function splitLines(text: string): { lines: string[]; trailingNewline: boolean; crlf: boolean } {
  const crlf = text.includes("\r\n") && !/(^|[^\r])\n/.test(text);
  const normalized = text.replace(/\r\n/g, "\n");
  if (normalized.length === 0) {
    return { lines: [], trailingNewline: false, crlf };
  }
  const trailingNewline = normalized.endsWith("\n");
  const body = trailingNewline ? normalized.slice(0, -1) : normalized;
  return { lines: body.split("\n"), trailingNewline, crlf };
}

function joinLines(lines: string[], trailingNewline: boolean, crlf: boolean): string {
  if (lines.length === 0) return "";
  const joined = lines.join("\n") + (trailingNewline ? "\n" : "");
  return crlf ? joined.replace(/\n/g, "\r\n") : joined;
}

/**
 * Computes minimal line-level edit hunks transforming `base` into `target` using Myers diff
 * (with patience/trimming of common prefix & suffix for O(ND) speed on real source files).
 */
function diffLineEdits(base: readonly string[], target: readonly string[]): LineEdit[] {
  let prefix = 0;
  const minLen = Math.min(base.length, target.length);
  while (prefix < minLen && base[prefix] === target[prefix]) prefix++;

  let suffix = 0;
  while (
    suffix < base.length - prefix &&
    suffix < target.length - prefix &&
    base[base.length - 1 - suffix] === target[target.length - 1 - suffix]
  ) {
    suffix++;
  }

  const a = base.slice(prefix, base.length - suffix);
  const b = target.slice(prefix, target.length - suffix);
  if (a.length === 0 && b.length === 0) return [];
  if (a.length === 0) {
    return [{ baseStart: prefix, baseEnd: prefix, replacement: [...b] }];
  }
  if (b.length === 0) {
    return [{ baseStart: prefix, baseEnd: prefix + a.length, replacement: [] }];
  }

  // LCS DP for moderate slices; fallback to single hunk for massive divergent files (> 2500 lines changed).
  const n = a.length;
  const m = b.length;
  if (n * m > 4_000_000) {
    return [{ baseStart: prefix, baseEnd: prefix + n, replacement: [...b] }];
  }

  const dp = new Int32Array((n + 1) * (m + 1));
  const cols = m + 1;
  for (let i = n - 1; i >= 0; i--) {
    const row = i * cols;
    const nextRow = (i + 1) * cols;
    for (let j = m - 1; j >= 0; j--) {
      if (a[i] === b[j]) {
        dp[row + j] = dp[nextRow + j + 1]! + 1;
      } else {
        dp[row + j] = Math.max(dp[nextRow + j]!, dp[row + j + 1]!);
      }
    }
  }

  // Walk DP table to collect equal anchor indices, then emit edits between anchors.
  const edits: LineEdit[] = [];
  let i = 0;
  let j = 0;
  while (i < n || j < m) {
    if (i < n && j < m && a[i] === b[j]) {
      i++;
      j++;
      continue;
    }
    const startI = i;
    const startJ = j;
    while (i < n || j < m) {
      if (i < n && j < m && a[i] === b[j]) break;
      if (i < n && (j === m || dp[(i + 1) * cols + j]! >= dp[i * cols + (j + 1)]!)) {
        i++;
      } else {
        j++;
      }
    }
    edits.push({
      baseStart: prefix + startI,
      baseEnd: prefix + i,
      replacement: b.slice(startJ, j),
    });
  }
  return edits;
}

function sameStringArray(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((v, idx) => v === b[idx]);
}

function editsOverlap(a: LineEdit, b: LineEdit): boolean {
  // Pure insertions at the exact same base offset overlap.
  if (a.baseStart === a.baseEnd && b.baseStart === b.baseEnd) {
    return a.baseStart === b.baseStart;
  }
  if (a.baseStart === a.baseEnd) {
    return a.baseStart >= b.baseStart && a.baseStart <= b.baseEnd;
  }
  if (b.baseStart === b.baseEnd) {
    return b.baseStart >= a.baseStart && b.baseStart <= a.baseEnd;
  }
  // Half-open base intervals [baseStart, baseEnd) overlap iff start < otherEnd && otherStart < end.
  return a.baseStart < b.baseEnd && b.baseStart < a.baseEnd;
}

export function mergeTextThreeWay(
  baseText: string,
  localText: string,
  incomingText: string,
): ThreeWayMergeResult {
  const normBase = baseText.replace(/\r\n/g, "\n");
  const normLocal = localText.replace(/\r\n/g, "\n");
  const normIncoming = incomingText.replace(/\r\n/g, "\n");

  if (normLocal === normIncoming) {
    return {
      kind: "clean",
      merged: localText,
      localChanged: normLocal !== normBase,
      incomingChanged: normIncoming !== normBase,
    };
  }
  if (normLocal === normBase) {
    return {
      kind: "clean",
      merged: incomingText,
      localChanged: false,
      incomingChanged: true,
    };
  }
  if (normIncoming === normBase) {
    return {
      kind: "clean",
      merged: localText,
      localChanged: true,
      incomingChanged: false,
    };
  }

  const base = splitLines(baseText);
  const local = splitLines(localText);
  const incoming = splitLines(incomingText);

  const localEdits = diffLineEdits(base.lines, local.lines);
  const incomingEdits = diffLineEdits(base.lines, incoming.lines);

  const conflicts: MergeConflictRange[] = [];
  const mergedLines: string[] = [];

  let basePos = 0;
  let li = 0;
  let ii = 0;

  while (li < localEdits.length || ii < incomingEdits.length) {
    const l = localEdits[li];
    const r = incomingEdits[ii];

    if (l && (!r || (l.baseEnd <= r.baseStart && !editsOverlap(l, r)))) {
      mergedLines.push(...base.lines.slice(basePos, l.baseStart));
      mergedLines.push(...l.replacement);
      basePos = l.baseEnd;
      li++;
      continue;
    }

    if (r && (!l || (r.baseEnd <= l.baseStart && !editsOverlap(l, r)))) {
      mergedLines.push(...base.lines.slice(basePos, r.baseStart));
      mergedLines.push(...r.replacement);
      basePos = r.baseEnd;
      ii++;
      continue;
    }

    // Overlapping edits: collect the full connected overlapping cluster across both sides.
    let clusterStart = Math.min(l!.baseStart, r!.baseStart);
    let clusterEnd = Math.max(l!.baseEnd, r!.baseEnd);
    const lGroup: LineEdit[] = [];
    const rGroup: LineEdit[] = [];

    let expanded = true;
    while (expanded) {
      expanded = false;
      while (
        li < localEdits.length &&
        (localEdits[li]!.baseStart < clusterEnd ||
          (localEdits[li]!.baseStart === clusterEnd &&
            localEdits[li]!.baseStart === localEdits[li]!.baseEnd))
      ) {
        const next = localEdits[li++]!;
        lGroup.push(next);
        if (next.baseEnd > clusterEnd) {
          clusterEnd = next.baseEnd;
          expanded = true;
        }
        if (next.baseStart < clusterStart) clusterStart = next.baseStart;
      }
      while (
        ii < incomingEdits.length &&
        (incomingEdits[ii]!.baseStart < clusterEnd ||
          (incomingEdits[ii]!.baseStart === clusterEnd &&
            incomingEdits[ii]!.baseStart === incomingEdits[ii]!.baseEnd))
      ) {
        const next = incomingEdits[ii++]!;
        rGroup.push(next);
        if (next.baseEnd > clusterEnd) {
          clusterEnd = next.baseEnd;
          expanded = true;
        }
        if (next.baseStart < clusterStart) clusterStart = next.baseStart;
      }
    }

    const materialize = (group: LineEdit[]): string[] => {
      const out: string[] = [];
      let cursor = clusterStart;
      for (const edit of group) {
        out.push(...base.lines.slice(cursor, edit.baseStart));
        out.push(...edit.replacement);
        cursor = edit.baseEnd;
      }
      out.push(...base.lines.slice(cursor, clusterEnd));
      return out;
    };

    const localSlice = materialize(lGroup);
    const incomingSlice = materialize(rGroup);

    if (sameStringArray(localSlice, incomingSlice)) {
      mergedLines.push(...base.lines.slice(basePos, clusterStart));
      mergedLines.push(...localSlice);
      basePos = clusterEnd;
    } else {
      conflicts.push({
        baseStart: clusterStart,
        baseEnd: clusterEnd,
        localLines: localSlice,
        incomingLines: incomingSlice,
      });
      basePos = clusterEnd;
    }
  }

  if (conflicts.length > 0) {
    return { kind: "conflict", conflicts };
  }

  mergedLines.push(...base.lines.slice(basePos));
  const trailingNewline =
    local.trailingNewline !== base.trailingNewline
      ? local.trailingNewline
      : incoming.trailingNewline;
  const crlf = base.crlf;

  return {
    kind: "clean",
    merged: joinLines(mergedLines, trailingNewline, crlf),
    localChanged: true,
    incomingChanged: true,
  };
}
