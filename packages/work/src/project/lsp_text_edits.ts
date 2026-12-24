/** A place in a text as language servers count: from zero, in lines and UTF-16 units. */
export interface LspPosition {
  line: number;
  character: number;
}
export interface LspRange {
  start: LspPosition;
  end: LspPosition;
}
export interface LspTextEdit {
  range: LspRange;
  newText: string;
}

export class StaleEditError extends Error {}

function lineStarts(text: string) {
  const starts = [0];
  for (let at = text.indexOf("\n"); at >= 0; at = text.indexOf("\n", at + 1)) starts.push(at + 1);
  return starts;
}

/** Applies a server's edits to a text with `\n` line ends, or throws when they don't fit it. */
export function applyTextEdits(
  text: string,
  edits: readonly LspTextEdit[],
  /** What each edit replaces has to hold this, so a text that changed since is noticed. */
  replaces?: string,
): string {
  const starts = lineStarts(text);
  const offset = ({ line, character }: LspPosition) => {
    const start = starts[line];
    // The end of a text may be named as the line after its last.
    if (start === undefined) {
      if (line === starts.length && character === 0) return text.length;
      throw new StaleEditError();
    }
    const end = (starts[line + 1] ?? text.length + 1) - 1;
    return Math.min(start + character, end);
  };
  const places = edits
    .map(({ range, newText }) => ({
      from: offset(range.start),
      to: offset(range.end),
      insert: newText.replace(/\r\n?/g, "\n"),
    }))
    .sort((a, b) => a.from - b.from || a.to - b.to);
  let result = "";
  let at = 0;
  for (const { from, to, insert } of places) {
    if (from < at || to < from) throw new StaleEditError();
    if (replaces && from !== to && !text.slice(from, to).includes(replaces))
      throw new StaleEditError();
    result += text.slice(at, from) + insert;
    at = to;
  }
  return result + text.slice(at);
}
