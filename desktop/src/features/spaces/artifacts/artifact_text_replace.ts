export interface ArtifactTextMatch {
  start: number;
  end: number;
  groups: string[];
}

export interface ArtifactFindOptions {
  caseSensitive: boolean;
  wholeWord: boolean;
  regexp: boolean;
}

export interface ArtifactFindResult {
  matches: ArtifactTextMatch[];
  capped: boolean;
  error?: string;
}

export const ARTIFACT_MAX_MATCHES = 10_000;

const escapeRegExp = (value: string) => value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

export type CompiledArtifactQuery = { ok: true; regex: RegExp } | { ok: false; error: string };

export function compileArtifactQuery(
  query: string,
  options: ArtifactFindOptions,
): CompiledArtifactQuery {
  if (!query) return { ok: false, error: "" };
  let source = options.regexp ? query : escapeRegExp(query);
  if (options.wholeWord) {
    source = `(?<![\\p{L}\\p{N}_])(?:${source})(?![\\p{L}\\p{N}_])`;
  }
  try {
    return {
      ok: true,
      regex: new RegExp(source, "gu" + (options.caseSensitive ? "" : "i")),
    };
  } catch {
    return { ok: false, error: "Invalid pattern" };
  }
}

export function findArtifactMatches(
  text: string,
  query: string,
  options: ArtifactFindOptions,
): ArtifactFindResult {
  if (!query) return { matches: [], capped: false };
  const compiled = compileArtifactQuery(query, options);
  if (!compiled.ok) return { matches: [], capped: false, error: compiled.error };
  const regex = compiled.regex;
  regex.lastIndex = 0;
  const matches: ArtifactTextMatch[] = [];
  let capped = false;
  for (;;) {
    const found = regex.exec(text);
    if (!found) break;
    if (found[0].length === 0) {
      regex.lastIndex = found.index + 1;
      if (regex.lastIndex > text.length) break;
      continue;
    }
    if (matches.length >= ARTIFACT_MAX_MATCHES) {
      capped = true;
      break;
    }
    matches.push({
      start: found.index,
      end: found.index + found[0].length,
      groups: Array.from(found, (group) => group ?? ""),
    });
  }
  return { matches, capped };
}

export function expandArtifactReplacement(
  replacement: string,
  match: ArtifactTextMatch,
  regexp: boolean,
): string {
  if (!regexp) return replacement;
  return replacement.replace(/\$(\$|&|\d)/g, (_, token: string) => {
    if (token === "$") return "$";
    if (token === "&") return match.groups[0] ?? "";
    return match.groups[Number(token)] ?? "";
  });
}

export function replaceSingleArtifactMatch(
  text: string,
  match: ArtifactTextMatch,
  replacement: string,
  regexp: boolean,
): { text: string; nextOffset: number } {
  const inserted = expandArtifactReplacement(replacement, match, regexp);
  return {
    text: text.slice(0, match.start) + inserted + text.slice(match.end),
    nextOffset: match.start + inserted.length,
  };
}

export function replaceAllArtifactMatches(
  text: string,
  matches: readonly ArtifactTextMatch[],
  replacement: string,
  regexp: boolean,
): { text: string; replaced: number } {
  if (!matches.length) return { text, replaced: 0 };
  const parts: string[] = [];
  let cursor = 0;
  let replaced = 0;
  for (const match of matches) {
    if (match.start < cursor) continue;
    parts.push(text.slice(cursor, match.start));
    parts.push(expandArtifactReplacement(replacement, match, regexp));
    cursor = match.end;
    replaced += 1;
  }
  parts.push(text.slice(cursor));
  return { text: parts.join(""), replaced };
}

export function formatArtifactMatchCount(current: number, total: number, capped: boolean): string {
  if (!total) return "No results";
  const count = capped
    ? `${ARTIFACT_MAX_MATCHES.toLocaleString("en-US")}+`
    : total.toLocaleString("en-US");
  return current >= 0 ? `${(current + 1).toLocaleString("en-US")} of ${count}` : count;
}
