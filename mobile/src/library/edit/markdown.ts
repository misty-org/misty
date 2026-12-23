/** Text and what is selected of it. */
export type Written = { text: string; start: number; end: number };

const letter = /[\p{L}\p{N}\p{M}'’]/u;

/** Puts marks such as ** around what is selected or the word at the caret, or takes them away. */
export function wrap({ text, start, end }: Written, mark: string): Written {
  let from = start;
  let to = end;
  if (from === to) {
    while (from > 0 && letter.test(text[from - 1]!)) from--;
    while (to < text.length && letter.test(text[to]!)) to++;
  }
  // Marks don't hold on to spaces.
  while (from < to && /\s/.test(text[from]!)) from++;
  while (to > from && /\s/.test(text[to - 1]!)) to--;
  const { length } = mark;
  const has = (at: number) => at >= 0 && text.slice(at, at + length) === mark;
  // One * around ** is not a mark of its own.
  const own = text[from - length - 1] !== mark[0] || text[to + length] !== mark[0] || length > 1;
  if (from !== to && has(from - length) && has(to) && own)
    return { text: text.slice(0, from - length) + text.slice(from, to) + text.slice(to + length), start: (start === end ? start : from) - length, end: (start === end ? start : to) - length };
  const caret = start === end && from !== to;
  return {
    text: text.slice(0, from) + mark + text.slice(from, to) + mark + text.slice(to),
    start: (caret ? start : from) + length,
    end: (caret ? start : to) + length,
  };
}

const markers = {
  bullet: /^(\s*)[-*+] (?!\[[ xX]\] )/,
  number: /^(\s*)\d+[.)] /,
  check: /^(\s*)[-*+] \[[ xX]\] /,
  quote: /^()> ?/,
};
export type LineMark = keyof typeof markers;
const anyMark = /^(\s*)(?:[-*+] \[[ xX]\] |[-*+] |\d+[.)] |> ?|#{1,6} )/;

function onLines({ text, start, end }: Written, change: (line: string, index: number, lines: readonly string[]) => string): Written {
  // Counting back from before the text would find a line break at its very start.
  const from = start ? text.lastIndexOf("\n", start - 1) + 1 : 0;
  const stop = text.indexOf("\n", end > start && text[end - 1] === "\n" ? end - 1 : end);
  const to = stop < 0 ? text.length : stop;
  const before = text.slice(from, to).split("\n");
  const after = before.map((line, index) => change(line, index, before));
  const grown = after.join("\n").length - (to - from);
  const first = after[0]!.length - before[0]!.length;
  return {
    text: text.slice(0, from) + after.join("\n") + text.slice(to),
    start: Math.max(from, start + first),
    end: Math.max(from, start === end ? start + first : end + grown),
  };
}

/** Makes the lines a list or a quote, or plain again when they all are one already. */
export const markLines = (written: Written, kind: LineMark) =>
  onLines(written, (line, index, lines) => {
    const own = markers[kind];
    if (lines.some((item) => own.test(item)) && lines.every((item) => own.test(item) || !item.trim())) return line.replace(own, "$1");
    if (!line.trim() && lines.length > 1) return line;
    const indent = /^\s*/.exec(line)![0];
    const words = line.replace(anyMark, "$1").slice(indent.length);
    return indent + { bullet: "- ", number: `${index + 1}. `, check: "- [ ] ", quote: "> " }[kind] + words;
  });

/** Goes from plain words to a large heading, then smaller ones, and back. */
export const heading = (written: Written) =>
  onLines(written, (line) => {
    const level = /^(#{1,6}) /.exec(line)?.[1]!.length ?? 0;
    const words = line.replace(anyMark, "");
    return level >= 3 ? words : `${"#".repeat(level + 1)} ${words}`;
  });

/** A link around what is selected, with its address selected to be typed. */
export function link({ text, start, end }: Written, url = "https://"): Written {
  const words = text.slice(start, end) || "link";
  const at = start + words.length + 3;
  return { text: `${text.slice(0, start)}[${words}](${url})${text.slice(end)}`, start: at, end: at + url.length };
}

/** What a new line in a list goes on with: the next item, or nothing after an empty one. Told the text with the new line in it. */
export function goOn({ text, start }: Written): Written | undefined {
  if (text[start - 1] !== "\n") return undefined;
  const from = text.lastIndexOf("\n", start - 2) + 1;
  const line = text.slice(from, start - 1);
  const [mark, indent, sign] = /^(\s*)([-*+] \[[ xX]\] |[-*+] |\d+[.)] |> )/.exec(line) ?? [];
  if (mark === undefined || sign === undefined) return undefined;
  if (!line.slice(mark.length).trim()) return { text: text.slice(0, from) + text.slice(start), start: from, end: from };
  const next = indent + sign.replace(/\[[xX]\]/, "[ ]").replace(/^\d+/, (number) => String(Number(number) + 1));
  return { text: text.slice(0, start) + next + text.slice(start), start: start + next.length, end: start + next.length };
}
