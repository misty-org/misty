// Replacing what a search in a project found. The search itself runs on the computer with the project.
import type { CodeFileEdit } from "./lsp_replies";
import type { LspTextEdit } from "./lsp_text_edits";
import type { ProjectSearchHit, ProjectSearchOptions } from "./project_access";

/** How many lines a computer answers a search with at most. */
export const MOST_SEARCH_HITS = 200;

const isWord = (sign: string | undefined) =>
  sign !== undefined && (/[\w]/.test(sign) || sign.toLowerCase() !== sign.toUpperCase());

function expressionOf(query: string, { regex, caseSensitive }: ProjectSearchOptions): RegExp {
  try {
    const source = regex ? query : query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    return new RegExp(source, caseSensitive ? "g" : "gi");
  } catch {
    throw new Error("This expression can be searched for, but not replaced here.");
  }
}

/** `$1`, `$&` and `$<name>` stand for what the expression found. Other searches replace with the words as they are. */
const filledIn = (replacement: string, match: RegExpMatchArray) =>
  replacement.replace(/\$(?:([$&])|(\d{1,2})|<([^>]+)>)/g, (whole, sign, number, name) => {
    if (sign) return sign === "$" ? "$" : match[0];
    if (name) return match.groups ? (match.groups[name] ?? "") : whole;
    return Number(number) > 0 && Number(number) < match.length
      ? (match[Number(number)] ?? "")
      : whole;
  });

/** What to change in a text so that every match on the found lines is replaced. */
export function replacementsIn(
  text: string,
  hits: readonly ProjectSearchHit[],
  query: string,
  replacement: string,
  options: ProjectSearchOptions,
): LspTextEdit[] {
  const expression = expressionOf(query, options);
  const lines = text.split("\n");
  return hits.flatMap(({ line, column }) => {
    const words = lines[line - 1] ?? "";
    const matches = [...words.matchAll(expression)].filter(
      ({ 0: found, index }) =>
        found &&
        (!options.wholeWord ||
          (isWord(words[index - 1]) !== isWord(found[0]) &&
            isWord(words[index + found.length]) !== isWord(found.at(-1)))),
    );
    // The file changed since, or the computer reads the expression in another way.
    if (!matches[0] || (column !== undefined && matches[0].index !== column - 1))
      throw new Error("The files changed since this search. Search again, then replace.");
    return matches.map((match) => ({
      range: {
        start: { line: line - 1, character: match.index },
        end: { line: line - 1, character: match.index + match[0].length },
      },
      newText: options.regex ? filledIn(replacement, match) : replacement,
    }));
  });
}

/** A change that turns all of one text into another, for taking back what was replaced. */
export function wholeTextEdit(relative: string, from: string, to: string): CodeFileEdit {
  const lines = from.split("\n");
  return {
    relative,
    seen: from,
    edits: [
      {
        range: {
          start: { line: 0, character: 0 },
          end: { line: lines.length - 1, character: lines.at(-1)!.length },
        },
        newText: to,
      },
    ],
  };
}
