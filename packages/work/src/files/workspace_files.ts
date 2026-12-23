/** Files in a workspace's folder, as another device asks the Misty app on that computer for them. */

export interface WorkspaceEntry {
  name: string;
  isDir: boolean;
  /** Left out of Git. */
  ignored?: boolean;
  /** Which state of the item this is. Changing it needs the same one. */
  revision?: string;
}

export interface WorkspaceContents {
  kind: "text" | "image" | "binary";
  /** With `\n` line endings, whatever the file has. */
  text?: string;
  /** The bytes in base64, for a file that isn't text and can be shown. */
  data?: string;
  size: number;
  changedAt: number;
  revision?: string;
  /** Only the start of the text is here, so it can't be changed. */
  truncated: boolean;
}

/** One change to a text. Every place is in the text before any of the changes. */
export interface TextEdit {
  at: number;
  remove: number;
  insert: string;
}

export interface FoundText {
  path: string;
  line: number;
  column: number;
  text: string;
  highlight?: [number, number];
}

export type WorkspaceFileChange =
  | { action: "createFile" | "createFolder"; path: string }
  | { action: "rename"; path: string; name: string; expected: string }
  | { action: "trash" | "duplicate"; path: string; expected: string };

export interface WorkspaceFileRequests {
  "workspace.files.list": {
    args: { workspace: string; path: string };
    answer: { entries: WorkspaceEntry[] };
  };
  "workspace.files.read": {
    args: { workspace: string; path: string };
    answer: WorkspaceContents;
  };
  /** Refused with `changed` when the file isn't what the edits were made on. */
  "workspace.files.save": {
    args: { workspace: string; path: string; revision: string; edits: TextEdit[] };
    answer: { revision: string };
  };
  "workspace.files.search": {
    args: { workspace: string; query: string };
    answer: { hits: FoundText[]; more: boolean };
  };
  "workspace.files.change": {
    args: { workspace: string; change: WorkspaceFileChange };
    answer: { done: true };
  };
}

/** The text with every edit made, or an error when one doesn't fit it. */
export function applyEdits(text: string, edits: readonly TextEdit[]): string {
  let made = "";
  let from = 0;
  for (const { at, remove, insert } of edits) {
    if (
      ![at, remove].every(Number.isSafeInteger) ||
      at < from ||
      remove < 0 ||
      at + remove > text.length
    )
      throw new Error("These changes don't fit the file.");
    made += text.slice(from, at) + insert;
    from = at + remove;
  }
  return made + text.slice(from);
}

/** One edit that turns `text` into `next`, leaving alone what both start and end with. */
export function editBetween(text: string, next: string): TextEdit[] {
  if (text === next) return [];
  const most = Math.min(text.length, next.length);
  let at = 0;
  while (at < most && text[at] === next[at]) at++;
  let end = 0;
  while (end < most - at && text[text.length - 1 - end] === next[next.length - 1 - end]) end++;
  return [{ at, remove: text.length - at - end, insert: next.slice(at, next.length - end) }];
}

export const inFolder = (folder: string, name: string) => (folder ? `${folder}/${name}` : name);
export const nameOf = (path: string) => path.slice(path.lastIndexOf("/") + 1);
export const folderOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf("/")));
