// Adapted from Orca shared/file-listing/file-name-filter-tokens and
// right-sidebar/file-explorer/combined-search/name-match-results.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
// Our host already indexes one verified root and returns relative paths only.
import { compareFileNames } from "./file_name_sort";
import { composeQuickOpenText, NON_ASCII } from "@/shared/lib/composed_path_search";

/** Explorer name-filter matching, shared so the host can filter a scan exactly like the renderer. */

export const FILE_NAME_FILTER_QUERY_MAX_BYTES = 2 * 1024;

export function isFileNameFilterQueryTooLarge(
  query: string,
  maxBytes = FILE_NAME_FILTER_QUERY_MAX_BYTES,
): boolean {
  return query.length > maxBytes || new TextEncoder().encode(query).byteLength > maxBytes;
}

// Scan whitespace without a split array on the renderer’s pasted-query hot path.
export function splitFileNameFilterTokens(query: string): string[] {
  const tokens: string[] = [];
  let tokenStart = -1;
  for (let index = 0; index <= query.length; index += 1) {
    const isEnd = index === query.length;
    if (!isEnd && !isFileNameFilterWhitespace(query.charCodeAt(index))) {
      if (tokenStart === -1) {
        tokenStart = index;
      }
      continue;
    }
    if (tokenStart !== -1) {
      tokens.push(query.slice(tokenStart, index).toLowerCase());
      tokenStart = -1;
    }
  }
  return tokens;
}

function isFileNameFilterWhitespace(code: number): boolean {
  return (
    code === 32 ||
    (code >= 9 && code <= 13) ||
    code === 160 ||
    code === 5760 ||
    (code >= 8192 && code <= 8202) ||
    code === 8232 ||
    code === 8233 ||
    code === 8239 ||
    code === 8287 ||
    code === 12288 ||
    code === 65279
  );
}

export function prepareFileNameFilterPaths(paths: readonly string[]): {
  path: string;
  lowerPath: string;
  composedPath: string;
}[] {
  return paths.map((path) => {
    const lowerPath = path.toLowerCase();
    return { path, lowerPath, composedPath: composeQuickOpenText(lowerPath) };
  });
}

export function createFileNameFilterMatcher(tokens: readonly string[]) {
  const composedTokens = tokens.map(composeQuickOpenText);
  const unicodeTokens = tokens.map((token) => NON_ASCII.test(token));
  const matches = (lowerPath: string, composedPath?: string): boolean => {
    for (let index = 0; index < tokens.length; index++) {
      if (lowerPath.includes(tokens[index])) {
        continue;
      }
      if (!unicodeTokens[index]) {
        return false;
      }
      composedPath ??= composeQuickOpenText(lowerPath);
      if (!composedPath.includes(composedTokens[index])) {
        return false;
      }
    }
    return true;
  };
  return { matches, usesUnicode: unicodeTokens.some(Boolean) };
}

export const NAME_MATCH_PREVIEW_LIMIT = 5;

export function isNameFilterQueryTooLarge(query: string): boolean {
  return isFileNameFilterQueryTooLarge(query);
}

function getNameFilterTokens(query: string): string[] {
  return isFileNameFilterQueryTooLarge(query) ? [] : splitFileNameFilterTokens(query);
}

/** Normalized, lowercased listing paths; prepare once per listing so keystrokes only run the matcher. */
export type NameMatchCandidates = readonly {
  path: string;
  lowerPath: string;
  composedPath: string;
}[];

export type NameMatch = {
  relativePath: string;
  name: string;
  dir: string;
  /** Basename ranges to highlight, sorted and non-overlapping. */
  ranges: readonly (readonly [number, number])[];
  /** Git-ignored; set only after the rendered rows are checked. */
  ignored?: boolean;
};

export type NameMatchResults = {
  total: number;
  matches: NameMatch[];
};

type RankedPath = { relativePath: string; nameStart: number; nameHit: boolean };

function compareRanked(a: RankedPath, b: RankedPath): number {
  if (a.nameHit !== b.nameHit) {
    return a.nameHit ? -1 : 1;
  }
  if (a.relativePath.length !== b.relativePath.length) {
    return a.relativePath.length - b.relativePath.length;
  }
  return compareFileNames(a.relativePath, b.relativePath);
}

function getBasenameStart(relativePath: string): number {
  return relativePath.lastIndexOf("/") + 1;
}

export function getNameMatchRanges(
  name: string,
  tokens: readonly string[],
): (readonly [number, number])[] {
  const lower = name.toLowerCase();
  // Case folding that changes length would misalign ranges with the visible name.
  if (lower.length !== name.length) {
    return [];
  }
  const ranges: [number, number][] = [];
  for (const token of tokens) {
    const start = lower.indexOf(token);
    if (start !== -1 && token.length > 0) {
      ranges.push([start, start + token.length]);
    }
  }
  ranges.sort((a, b) => a[0] - b[0]);
  const merged: [number, number][] = [];
  for (const range of ranges) {
    const last = merged.at(-1);
    if (last && range[0] <= last[1]) {
      last[1] = Math.max(last[1], range[1]);
    } else {
      merged.push([range[0], range[1]]);
    }
  }
  return merged;
}

/** Filters listed files by the explorer name tokens; selects only `limit` best rows so typing never sorts the whole match set. */
export function findNameMatches({
  candidates,
  query,
  limit,
}: {
  candidates: NameMatchCandidates;
  query: string;
  /** null returns every match, fully sorted. */
  limit: number | null;
}): NameMatchResults {
  const tokens = getNameFilterTokens(query);
  if (tokens.length === 0) {
    return { total: 0, matches: [] };
  }
  // Candidates carry composed (NFC) paths, so decomposed names still match a non-ASCII token.
  const { matches } = createFileNameFilterMatcher(tokens);
  let total = 0;
  const kept: RankedPath[] = [];
  for (const { path: relativePath, lowerPath, composedPath } of candidates) {
    if (!matches(lowerPath, composedPath)) {
      continue;
    }
    total += 1;
    const nameStart = getBasenameStart(relativePath);
    const lowerName = relativePath.slice(nameStart).toLowerCase();
    const candidate = {
      relativePath,
      nameStart,
      nameHit: matches(lowerName),
    };
    if (limit === null) {
      kept.push(candidate);
      continue;
    }
    if (kept.length === limit && compareRanked(candidate, kept[limit - 1]) >= 0) {
      continue;
    }
    let index = kept.length;
    while (index > 0 && compareRanked(candidate, kept[index - 1]) < 0) {
      index -= 1;
    }
    kept.splice(index, 0, candidate);
    if (kept.length > limit) {
      kept.pop();
    }
  }
  if (limit === null) {
    kept.sort(compareRanked);
  }
  return {
    total,
    matches: kept.map(({ relativePath, nameStart }) => {
      const name = relativePath.slice(nameStart);
      return {
        relativePath,
        name,
        dir: nameStart > 0 ? relativePath.slice(0, nameStart - 1) : "",
        ranges: getNameMatchRanges(name, tokens),
      };
    }),
  };
}
