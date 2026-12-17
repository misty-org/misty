// Adapted from Orca, src/renderer/src/lib/editor/navigation/
// definition-candidate-ranking.ts and workspace-symbol-resolver.ts. MIT, Copyright (c) 2026 Lovecast Inc.
const IMPLEMENTATION_PENALTY_PATTERN =
  /(?:^|\/)(?:__tests__|__mocks__|tests?|specs?|fixtures?|mocks?|stories)\/|\.(?:test|spec|stories|mock)\.[^/]+$/i;
const TYPE_DECL_PENALTY_PATTERN = /\.d\.[^/]+$/i;
/** Scores cross-file candidate files so nearby implementation files rank ahead of tests and mocks. */
export function scoreCandidateFile(
  candidateRel: string,
  currentRel: string,
  symbolName: string,
): number {
  let score = 0;
  const candLower = candidateRel.toLowerCase();
  const symLower = symbolName.toLowerCase();
  const baseName = candLower.slice(candLower.lastIndexOf("/") + 1).replace(/\.[^.]+$/, "");

  if (baseName === symLower || baseName.replace(/[-_]/g, "") === symLower.replace(/[-_]/g, "")) {
    score += 40;
  } else if (baseName.includes(symLower)) {
    score += 18;
  }

  const curParts = currentRel.split("/").slice(0, -1);
  const candParts = candidateRel.split("/").slice(0, -1);
  let shared = 0;
  while (
    shared < curParts.length &&
    shared < candParts.length &&
    curParts[shared] === candParts[shared]
  ) {
    shared += 1;
  }
  score += shared * 10;
  if (shared === curParts.length && shared === candParts.length) {
    score += 15;
  }

  if (IMPLEMENTATION_PENALTY_PATTERN.test(candidateRel)) {
    score -= 35;
  }
  if (TYPE_DECL_PENALTY_PATTERN.test(candidateRel)) {
    score -= 10;
  }
  return score;
}

export async function mapWithBoundedConcurrency<T, R>(
  items: readonly T[],
  concurrency: number,
  mapper: (item: T) => Promise<R>,
): Promise<R[]> {
  const results = Array.from<R>({ length: items.length });
  let nextIndex = 0;
  const workerCount = Math.min(concurrency, items.length);
  await Promise.all(
    Array.from({ length: workerCount }, async () => {
      while (nextIndex < items.length) {
        const index = nextIndex;
        nextIndex += 1;
        results[index] = await mapper(items[index]);
      }
    }),
  );
  return results;
}
export const DECLARATION_LINE_HINT =
  /\b(?:function|class|interface|type|enum|const|let|var|def|func|fn|struct|trait|impl|mod|module|namespace|record|typedef)\b|\w+\s*\([^)\n]{0,160}\)\s*\{/;
export const TEST_FILE_PENALTY =
  /(?:^|\/)(?:__tests__|__mocks__|tests?|specs?|fixtures?|mocks?)\/|\.(?:test|spec)\.[^/]+$/i;

/** Scores how closely a symbol name matches `query` (0 = no match, higher = better). */
export function scoreWorkspaceSymbolMatch(symbolName: string, rawQuery: string): number {
  const query = rawQuery.trim();
  if (!query || !symbolName) {
    return 0;
  }
  if (symbolName === query) {
    return 1000;
  }
  const symLower = symbolName.toLowerCase();
  const qLower = query.toLowerCase();
  if (symLower === qLower) {
    return 900;
  }
  if (symbolName.startsWith(query)) {
    return 800 - Math.min(200, symbolName.length - query.length);
  }
  if (symLower.startsWith(qLower)) {
    return 700 - Math.min(200, symbolName.length - query.length);
  }
  const subIdx = symLower.indexOf(qLower);
  if (subIdx !== -1) {
    const prev = subIdx > 0 ? symbolName[subIdx - 1] : "";
    const isBoundary =
      prev === "_" ||
      prev === "-" ||
      (prev >= "a" && prev <= "z" && symbolName[subIdx] >= "A" && symbolName[subIdx] <= "Z");
    return (isBoundary ? 550 : 400) - Math.min(150, subIdx * 3 + symbolName.length);
  }
  return 0;
}
