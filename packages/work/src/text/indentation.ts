/** Languages whose own formatters say how a step is written. Everything else gets two spaces until a file says otherwise. */
const usual: [RegExp, string][] = [
  [/(\.(go|mk|tsv)|^(gnu)?makefile|^go\.(mod|work))$/i, "\t"],
  [/\.(py|pyi|rs|java|kt|kts|swift|c|h|cc|cpp|hpp|m|mm|cs|php|zig|gradle)$/i, "    "],
];

/** How a file writes one step of indentation: as its own lines do, or else as its language does. */
export function indentationOf(lines: Iterable<string>, name: string) {
  let tabs = 0;
  let spaced = 0;
  let before = 0;
  const steps = new Map<number, number>();
  for (const line of lines) {
    if (!line.trim()) continue;
    if (line.startsWith("\t")) {
      tabs++;
      continue;
    }
    const width = line.length - line.trimStart().length;
    if (width) spaced++;
    // One more space only lines something up, such as the stars of a comment.
    const step = Math.abs(width - before);
    if (step > 1 && step <= 8) steps.set(step, (steps.get(step) ?? 0) + 1);
    before = width;
  }
  if (tabs > spaced) return "\t";
  const [most] = [...steps].sort(([a, much], [b, more]) => more - much || a - b);
  if (most) return " ".repeat(most[0]);
  const file = name.slice(name.lastIndexOf("/") + 1);
  return usual.find(([kind]) => kind.test(file))?.[1] ?? "  ";
}
