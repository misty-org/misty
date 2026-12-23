/** A `@` that is being typed, and what comes after it. */
export interface FileTrigger {
  query: string;
  start: number;
  end: number;
}

const typing = /(?:^|\s)@(?:"([^"\n]*)|([^\s"@]*))$/;

/** The file reference being typed at `cursor`. One in quotes can hold spaces. */
export function detectFileTrigger(text: string, cursor: number): FileTrigger | null {
  const next = text[cursor];
  if (next !== undefined && !/\s/.test(next)) return null;
  const match = typing.exec(text.slice(0, cursor));
  if (!match) return null;
  const at = match.index + match[0].indexOf("@");
  return { query: match[1] ?? match[2] ?? "", start: at, end: cursor };
}

/** How a message names a file. A plain name needs quotes, or it would read as a person's name. */
export const fileReference = (path: string) =>
  /^[\p{L}\p{M}\p{N}_.-]+(?:\/[\p{L}\p{M}\p{N}_.-]+)+$/u.test(path) ? `@${path}` : `@"${path}"`;

export function withFileReference(text: string, { start, end }: FileTrigger, path: string): string {
  const after = text.slice(end);
  return `${text.slice(0, start)}${fileReference(path)}${after.startsWith(" ") ? "" : " "}${after}`;
}
