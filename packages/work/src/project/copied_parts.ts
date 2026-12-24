/** Lines `[from, to)` of the source with this number. */
export type CopiedPart = [source: number, from: number, to: number];

const MOST_PARTS = 5_000;
/** How many places of a line that repeats are compared. */
const MOST_PLACES = 16;

const linesOf = (text: string): string[] => text.match(/[^\n]*\n|[^\n]+$/g) ?? [];

/**
 * Says how to put a text together from lines of others, so that it can be kept without keeping what
 * is in it. `undefined` when a line is in none of them.
 */
export function copiedParts(text: string, sources: readonly string[]): CopiedPart[] | undefined {
  const all = sources.map(linesOf);
  const places = new Map<string, [number, number][]>();
  all.forEach((lines, source) =>
    lines.forEach((line, at) => {
      const known = places.get(line);
      if (!known) places.set(line, [[source, at]]);
      else if (known.length < MOST_PLACES) known.push([source, at]);
    }),
  );
  const lines = linesOf(text);
  const parts: CopiedPart[] = [];
  for (let at = 0; at < lines.length;) {
    let best: CopiedPart | undefined;
    for (const [source, from] of places.get(lines[at]!) ?? []) {
      const other = all[source]!;
      let count = 1;
      while (at + count < lines.length && other[from + count] === lines[at + count]) count++;
      if (!best || count > best[2] - best[1]) best = [source, from, from + count];
    }
    if (!best || parts.length === MOST_PARTS) return undefined;
    parts.push(best);
    at += best[2] - best[1];
  }
  return parts;
}

/** The lines of a text that none of the others has. */
export function linesOnlyIn(text: string, others: readonly string[]): string {
  const known = new Set(others.flatMap(linesOf));
  return linesOf(text)
    .filter((line) => !known.has(line))
    .join("");
}

/** The text again, or `undefined` when a source no longer has those lines. */
export function joinedParts(
  parts: readonly CopiedPart[],
  sources: readonly string[],
): string | undefined {
  const all = sources.map(linesOf);
  let text = "";
  for (const [source, from, to] of parts) {
    const lines = all[source];
    if (!lines || from < 0 || to > lines.length) return undefined;
    text += lines.slice(from, to).join("");
  }
  return text;
}
