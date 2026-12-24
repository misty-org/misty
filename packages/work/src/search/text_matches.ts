export interface TextMatchRange {
  start: number;
  end: number;
}

export interface TextSearchOptions {
  caseSensitive?: boolean;
  wholeWord?: boolean;
  regexp?: boolean;
}

const WORD_CHAR = /[\p{L}\p{N}_]/u;

function codePointBefore(text: string, index: number): string {
  if (index <= 0) return "";
  const last = text.charCodeAt(index - 1);
  if (last >= 0xdc00 && last <= 0xdfff && index >= 2) {
    const full = text.codePointAt(index - 2);
    return full === undefined ? text.charAt(index - 1) : String.fromCodePoint(full);
  }
  return text.charAt(index - 1);
}

function codePointAt(text: string, index: number): string {
  if (index < 0 || index >= text.length) return "";
  const point = text.codePointAt(index);
  return point === undefined ? "" : String.fromCodePoint(point);
}

function isWholeWord(text: string, start: number, end: number): boolean {
  return !WORD_CHAR.test(codePointBefore(text, start)) && !WORD_CHAR.test(codePointAt(text, end));
}

export interface TextMatcher {
  exec(text: string): TextMatchRange[];
}

export function createMatcher(query: string, options: TextSearchOptions): TextMatcher | null {
  const needle = query.trim();
  if (!needle) return null;
  if (options.regexp) {
    let regexp: RegExp;
    try {
      regexp = new RegExp(needle, options.caseSensitive ? "g" : "gi");
    } catch {
      return null;
    }
    return {
      exec(text) {
        const matches: TextMatchRange[] = [];
        regexp.lastIndex = 0;
        for (let found = regexp.exec(text); found; found = regexp.exec(text)) {
          const start = found.index;
          const end = start + found[0].length;
          if (end === start) {
            regexp.lastIndex += 1;
            continue;
          }
          if (!options.wholeWord || isWholeWord(text, start, end)) {
            matches.push({ start, end });
          }
        }
        return matches;
      },
    };
  }
  const literal = options.caseSensitive ? needle : needle.toLowerCase();
  return {
    exec(text) {
      const haystack = options.caseSensitive ? text : text.toLowerCase();
      const matches: TextMatchRange[] = [];
      let from = 0;
      for (;;) {
        const at = haystack.indexOf(literal, from);
        if (at === -1) break;
        const end = at + literal.length;
        if (!options.wholeWord || isWholeWord(text, at, end)) {
          matches.push({ start: at, end });
        }
        from = end;
      }
      return matches;
    },
  };
}

export function findStringMatches(
  text: string,
  query: string,
  options: TextSearchOptions = {},
): TextMatchRange[] {
  const matcher = createMatcher(query, options);
  return matcher ? matcher.exec(text) : [];
}
