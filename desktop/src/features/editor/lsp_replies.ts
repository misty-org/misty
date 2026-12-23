import { uriToRelativePath } from "./editor_lsp_types";
import type { LspRange, LspTextEdit } from "./lsp_text_edits";

/** A place in the code, counted from one as people do. */
export interface CodePlace {
  /** `null` outside the project, such as in a language's own library. */
  relative: string | null;
  uri: string;
  line: number;
  column: number;
}

/** One file's part of a change across the project. */
export interface CodeFileEdit {
  relative: string;
  /** The text the edits are for, when the server got it from the editor instead of the disk. */
  seen?: string;
  edits: LspTextEdit[];
}

const isObject = (value: unknown): value is Record<string, unknown> =>
  !!value && typeof value === "object";

/** Reads what a server answers to "where is this defined" or "who uses this". */
export function readPlaces(root: string, reply: unknown): CodePlace[] {
  const list = Array.isArray(reply) ? reply : reply ? [reply] : [];
  const places = new Map<string, CodePlace>();
  for (const item of list) {
    if (!isObject(item)) continue;
    const uri = item.targetUri ?? item.uri;
    const range = (item.targetSelectionRange ?? item.targetRange ?? item.range) as
      LspRange | undefined;
    if (typeof uri !== "string" || !range?.start) continue;
    const relative = uriToRelativePath(root, uri) || null;
    const line = range.start.line + 1;
    const column = range.start.character + 1;
    places.set(`${relative ?? uri}:${line}:${column}`, { relative, uri, line, column });
  }
  return [...places.values()].sort(
    (a, b) =>
      (a.relative ?? a.uri).localeCompare(b.relative ?? b.uri) ||
      a.line - b.line ||
      a.column - b.column,
  );
}

/** Reads a change across files, or says why Misty can't make all of it. */
export function readFileEdits(root: string, reply: unknown): CodeFileEdit[] {
  const files = new Map<string, CodeFileEdit>();
  const add = (uri: unknown, edits: unknown) => {
    const relative = typeof uri === "string" ? uriToRelativePath(root, uri) : null;
    if (!relative)
      throw new Error("This is also used outside the project, so nothing was renamed.");
    const file = files.get(relative) ?? { relative, edits: [] };
    for (const edit of Array.isArray(edits) ? edits : [])
      if (isObject(edit) && edit.range && typeof edit.newText === "string")
        file.edits.push({ range: edit.range as LspRange, newText: edit.newText });
    files.set(relative, file);
  };
  if (!isObject(reply)) return [];
  if (Array.isArray(reply.documentChanges))
    for (const change of reply.documentChanges as unknown[]) {
      if (!isObject(change)) continue;
      if (change.kind)
        throw new Error("This name belongs to a file. Rename the file in the file list instead.");
      add((change.textDocument as { uri?: unknown } | undefined)?.uri, change.edits);
    }
  else if (isObject(reply.changes))
    for (const [uri, edits] of Object.entries(reply.changes)) add(uri, edits);
  return [...files.values()].filter((file) => file.edits.length > 0);
}
