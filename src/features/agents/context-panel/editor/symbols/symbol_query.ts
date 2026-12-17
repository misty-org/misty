// Adapted from Orca src/renderer/src/lib/editor/navigation/{workspace-symbol-resolver,
// symbol-references-resolver,direct-import-definition-resolver}.ts.
// MIT, Copyright (c) 2026 Lovecast Inc.
import { resolveDirectImport } from "./symbol_exports";
import { findLocalSymbolImport } from "./symbol_imports";
import {
  DECLARATION_LINE_HINT,
  mapWithBoundedConcurrency,
  scoreCandidateFile,
  TEST_FILE_PENALTY,
} from "./symbol_ranking";
import {
  familyOf,
  includePattern,
  MAX_PARSE_BYTES,
  parseSymbols,
  type SymbolSite,
} from "./symbol_syntax";

export interface EditorSymbols {
  relative: string;
  index(): Promise<readonly string[]>;
  search(
    query: string,
    caseSensitive: boolean,
    include: string,
  ): Promise<readonly { path: string; text: string }[]>;
  read(relative: string): Promise<string | undefined>;
  drafts(): ReadonlyMap<string, string>;
  open(target: { relative: string; line: number; column: number }): void;
}
type Request = {
  action: "workspace" | "outline" | "definition" | "references";
  query: string;
  text: string;
  cursor: number;
  signal: AbortSignal;
};
const READ_CONCURRENCY = 6;
const MAX_REFERENCE_FILES = 30;
const MAX_CANDIDATE_FILES = 16;
const MAX_TOTAL_REFERENCES = 500;

export async function resolveSymbols(
  host: EditorSymbols,
  { action, query, text, cursor, signal }: Request,
) {
  const relative = host.relative;
  const family = familyOf(relative);
  const partial = action === "workspace";
  const references = action === "references";
  const locating = references || action === "definition";
  if (signal.aborted || query.length > 256 || (partial && query.length < 2) || (locating && !query))
    return [];
  if (!partial && !family) throw new Error("Symbol navigation isn’t available for this file type.");
  if (!partial && text.length > MAX_PARSE_BYTES)
    throw new Error("This file is too large for symbol navigation.");
  const local = await parseSymbols({
    relative,
    text,
    query: query || undefined,
    partial,
    references,
    cursor: locating ? cursor : undefined,
    signal,
  });
  if (signal.aborted || (locating && !local.identifier)) return [];
  if (action === "outline") return local.sites;
  if (action === "definition" && local.sites.length) {
    const best = Math.max(...local.sites.map((site) => site.score));
    return local.sites.filter((site) => site.score === best);
  }
  const drafts = host.drafts();
  const read = async (path: string) => {
    if (signal.aborted) return;
    const content = drafts.get(path) ?? (await host.read(path));
    if (!signal.aborted && content !== undefined && content.length <= MAX_PARSE_BYTES)
      return content;
  };
  const binding =
    locating && (family === "ecmascript" || family === "python")
      ? findLocalSymbolImport(local.imports, query, family)
      : null;
  if (binding && action === "definition" && (family === "ecmascript" || family === "python")) {
    const matches = await resolveDirectImport(
      relative,
      binding,
      new Set(await host.index()),
      read,
      signal,
    );
    if (matches.length) return matches;
  }
  if (signal.aborted) return [];
  const needle = binding?.importedName ?? query;
  const matches = await host.search(needle, !partial, includePattern(partial ? undefined : family));
  if (signal.aborted) return [];
  const candidates = new Map<string, number>();
  const consider = (path: string, snippet: string) => {
    if (path === relative || !familyOf(path) || (!partial && familyOf(path) !== family)) return;
    const score =
      scoreCandidateFile(path, relative, needle) +
      (!references && DECLARATION_LINE_HINT.test(snippet) ? 80 : 0);
    candidates.set(path, Math.max(candidates.get(path) ?? -Infinity, score));
  };
  for (const match of matches) if (!drafts.has(match.path)) consider(match.path, match.text);
  for (const [path, draft] of drafts) {
    if (draft.length > MAX_PARSE_BYTES) continue;
    const index = partial
      ? draft.toLowerCase().indexOf(needle.toLowerCase())
      : draft.indexOf(needle);
    if (index >= 0) consider(path, draft.slice(Math.max(0, index - 60), index + 100));
  }
  const ranked = [...candidates]
    .sort((a, b) => b[1] - a[1])
    .slice(0, references ? MAX_REFERENCE_FILES : MAX_CANDIDATE_FILES);
  const groups = await mapWithBoundedConcurrency(
    ranked,
    READ_CONCURRENCY,
    async ([path]): Promise<SymbolSite[]> => {
      const content = await read(path);
      if (content === undefined) return [];
      const doc = await parseSymbols({
        relative: path,
        text: content,
        query: needle,
        partial,
        references,
        signal,
      });
      return doc.sites;
    },
  );
  if (signal.aborted) return [];
  const results = [...local.sites, ...groups.flat()];
  if (!partial) return results.slice(0, MAX_TOTAL_REFERENCES);
  const rank = (hit: SymbolSite) => hit.score - (TEST_FILE_PENALTY.test(hit.relative) ? 40 : 0);
  return results
    .sort((a, b) => rank(b) - rank(a) || a.relative.localeCompare(b.relative) || a.line - b.line)
    .slice(0, 50);
}
