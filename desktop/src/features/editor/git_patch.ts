import type { GitDiffFile } from "@misty/work/git/repository_types";

const ESCAPES: Record<string, number> = {
  a: 7,
  b: 8,
  t: 9,
  n: 10,
  v: 11,
  f: 12,
  r: 13,
  '"': 34,
  "\\": 92,
};

/** Git writes a path with special characters in quotes, one byte at a time. */
function unquote(value: string): string {
  if (!value.startsWith('"') || !value.endsWith('"')) return value;
  const bytes: number[] = [];
  const encoder = new TextEncoder();
  for (const [part, octal, letter] of value
    .slice(1, -1)
    .matchAll(/\\([0-3][0-7]{2})|\\(.)|[^\\]+/gsu))
    if (octal) bytes.push(Number.parseInt(octal, 8));
    else if (letter) bytes.push(ESCAPES[letter] ?? letter.charCodeAt(0));
    else bytes.push(...encoder.encode(part));
  return new TextDecoder().decode(new Uint8Array(bytes));
}

function sourcePath(value: string): string | undefined {
  const path = unquote(value.split("\t", 1)[0]!);
  return path && path !== "/dev/null" ? path.replace(/^[ab]\//, "") : undefined;
}

/** The names in a file's first line, for changes of only its mode or of bytes. */
function headerPaths(header: string): [string | undefined, string | undefined] {
  const middle = (header.length - 1) / 2;
  if (/^ "?b\//.test(header.slice(middle))) {
    const names = [sourcePath(header.slice(0, middle)), sourcePath(header.slice(middle + 1))];
    if (names[0] === names[1]) return [names[0], names[1]];
  }
  const at = Math.max(header.lastIndexOf(' "b/'), header.lastIndexOf(" b/"));
  return at < 0
    ? [undefined, undefined]
    : [sourcePath(header.slice(0, at)), sourcePath(header.slice(at + 1))];
}

function fileOf(patch: string): GitDiffFile | undefined {
  const [header = "", ...lines] = patch.split("\n");
  if (!header.startsWith("diff --git ")) return undefined;
  let [before, after] = headerPaths(header.slice("diff --git ".length));
  let [added, removed, inside] = [0, 0, false];
  for (const line of lines) {
    if (line.startsWith("@@ ")) inside = true;
    else if (inside) {
      if (line.startsWith("+")) added++;
      else if (line.startsWith("-")) removed++;
    } else if (line.startsWith("--- ")) before = sourcePath(line.slice(4));
    else if (line.startsWith("+++ ")) after = sourcePath(line.slice(4));
    else {
      const [, side, name] = /^(?:rename|copy) (from|to) (.*)$/.exec(line) ?? [];
      if (side === "from") before = unquote(name!);
      else if (side === "to") after = unquote(name!);
    }
  }
  const path = after ?? before;
  if (!path) return undefined;
  return { path, previousPath: before === path ? null : (before ?? null), added, removed, patch };
}

/** A patch by file, each with exactly its own part of the text. */
export const splitPatch = (patch: string): GitDiffFile[] =>
  patch.split(/(?<=\n)(?=diff --git )/).flatMap((part) => fileOf(part) ?? []);
