import { isDataset } from "./editorTabs";
import { invoke } from "@api/native/invoke";
import type { FileText } from "@misty/core/project/fileText";
import { isAbsoluteFolder } from "@misty/core/project/remoteFolder";
import {
  audioMimeTypes,
  imageMimeTypes,
  officeExtensions,
  videoMimeTypes,
} from "@features/files/access/mediaTypes";
import { compareDirEntries, compareFileNames } from "@misty/core/files/fileNameSort";
import { rankQuickOpenFilesWithHistory } from "./quickOpenHistoryRanking";
import { parseQuickOpenQueryTarget } from "./quickOpenQueryTarget";

export interface WorkspaceRoot {
  account: string;
  root: string;
}
export interface FileTarget {
  relative: string;
  line?: number;
  column?: number;
  /** Opens behind the pane in front of the person. */
  behind?: boolean;
}
export interface WorkspaceFile {
  kind: "text" | "image" | "binary";
  text: string | null;
  size: number;
  mtimeMs: number;
  revision?: string;
  rangeRevision?: string;
  truncated: boolean;
}
export interface FolderItem {
  mutationRevision?: string;
  name: string;
  isDir: boolean;
  ignored?: boolean;
}

function validPart(part: string) {
  return !!part && ![".", "..", ".git"].includes(part.toLowerCase()) && !/[\0/\\:]/.test(part);
}
export function validRelative(path: string) {
  return path.length > 0 && path.split("/").every(validPart);
}
function location({ account, root }: WorkspaceRoot, relative: string) {
  if (!account || !isAbsoluteFolder(root) || (relative !== "" && !validRelative(relative)))
    throw new Error("Choose a file in this workspace.");
  const sep = root.includes("\\") ? "\\" : "/";
  const path = relative ? root.replace(/[\\/]+$/, "") + sep + relative.split("/").join(sep) : root;
  return { account, path, workspaceRoot: root };
}
export async function listWorkspaceDirectory(owner: WorkspaceRoot, relative: string) {
  const entries = await invoke<FolderItem[]>("project_list_dir", location(owner, relative));
  return entries
    .filter((item) => validPart(item.name))
    .sort((a, b) =>
      compareDirEntries(
        { name: a.name, isDirectory: a.isDir },
        { name: b.name, isDirectory: b.isDir },
      ),
    );
}
export function previewMimeType(relative: string): string | undefined {
  const name = relative.split("/").pop() ?? relative;
  const dot = name.lastIndexOf(".");
  if (dot < 0) return undefined;
  const ext = name.slice(dot + 1).toLowerCase();
  return (
    imageMimeTypes[ext] ??
    videoMimeTypes[ext] ??
    audioMimeTypes[ext] ??
    (ext === "pdf"
      ? "application/pdf"
      : officeExtensions.has(ext)
        ? "application/octet-stream"
        : undefined)
  );
}

export async function readWorkspaceFile(owner: WorkspaceRoot, relative: string) {
  if (!validRelative(relative)) throw new Error("Choose a file in this workspace.");
  const args = location(owner, relative);
  const file = await invoke<WorkspaceFile>("project_read_file", args);
  const mime = previewMimeType(relative);
  if (file.kind !== "image" && !(file.kind === "binary" && mime)) return { file };
  const bytes = await invoke<ArrayBuffer>("project_read_bytes", args);
  return { file, blob: new Blob([bytes], mime ? { type: mime } : undefined), mime };
}
// A host that predates rangeRevision would ignore the optional range argument
// and read the entire file. Never request bytes unless it advertised support.
export function canPageDataset(path: string, file: WorkspaceFile) {
  return (
    isDataset(path) &&
    validRelative(path) &&
    file.kind === "text" &&
    file.truncated &&
    typeof file.rangeRevision === "string" &&
    /^[a-f0-9]{64}$/.test(file.rangeRevision) &&
    Number.isSafeInteger(file.size) &&
    file.size > 1024 * 1024 &&
    file.size <= 100 * 1024 * 1024
  );
}

export async function readDatasetRange(
  owner: WorkspaceRoot,
  path: string,
  file: WorkspaceFile,
  offset: number,
  length: number,
) {
  if (
    !canPageDataset(path, file) ||
    !Number.isSafeInteger(offset) ||
    offset < 0 ||
    !Number.isSafeInteger(length) ||
    length < 0 ||
    length > 256 * 1024 ||
    (length === 0 && offset !== 0) ||
    offset > file.size - length
  )
    throw new Error("Choose a range within this table.");
  const buffer = await invoke<ArrayBuffer>("project_read_bytes", {
    ...location(owner, path),
    range: { offset, length, revision: file.rangeRevision },
  });
  if (buffer.byteLength !== length) throw new Error("Reload the table before continuing.");
  return new Uint8Array(buffer);
}

export function readWorkspaceVersion(owner: WorkspaceRoot, relative: string) {
  if (!validRelative(relative)) throw new Error("Choose a file in this workspace.");
  return invoke<WorkspaceFile>("project_read_file", location(owner, relative));
}

export function watchWorkspaceFile(
  owner: WorkspaceRoot,
  relative: string,
  watchId: string,
  revision: string | null,
) {
  if (!validRelative(relative)) throw new Error("Choose a file in this workspace.");
  return invoke<"changed" | "timeout" | "cancelled">("project_workspace_file_changed", {
    ...location(owner, relative),
    watchId,
    revision,
  });
}

/** Waits until something in a folder on this computer changes. The same id carries on. */
export function watchWorkspace(account: string, root: string, watchId: string, stop = false) {
  return invoke<"changed" | "timeout" | "cancelled">("project_workspace_changed", {
    account,
    workspaceRoot: root,
    watchId,
    stopWatching: stop,
  });
}

export async function readWorkspaceText(owner: WorkspaceRoot, relative: string) {
  if (!validRelative(relative)) throw new Error("Choose a file in this workspace.");
  const file = await invoke<WorkspaceFile>("project_read_file", location(owner, relative));
  if (file.kind === "text" && !file.truncated && file.text !== null)
    return file.text.replace(/\r\n/g, "\n");
}
export async function indexWorkspaceFiles(owner: WorkspaceRoot) {
  const entries = await invoke<{ rel: string; isDir: boolean }[]>(
    "project_file_index",
    location(owner, ""),
  );
  return entries
    .filter((item) => !item.isDir && validRelative(item.rel))
    .map((item) => item.rel)
    .sort(compareFileNames);
}
export function workspaceMatches(
  text: string,
  files: string[],
  recent: readonly string[],
): FileTarget[] {
  const { pathQuery, line, column } = parseQuickOpenQueryTarget(text);
  return rankQuickOpenFilesWithHistory(pathQuery, files, recent, () => false).map(({ path }) => ({
    relative: path,
    line,
    column,
  }));
}

export function workspaceAbsolutePath(owner: WorkspaceRoot, relative: string) {
  return location(owner, relative).path;
}
export async function saveWorkspaceFile(
  owner: WorkspaceRoot,
  relative: string,
  expected: string,
  content: string,
) {
  if (!validRelative(relative)) throw new Error("Choose a file in this workspace.");
  await invoke<void>("project_write_file", { ...location(owner, relative), expected, content });
}

export interface SearchOptions {
  caseSensitive: boolean;
  wholeWord: boolean;
  regex: boolean;
  include: string;
  exclude: string;
}
type WorkspaceSearchHit = {
  path: string;
  line: number;
  column: number;
  text: string;
  highlight?: [number, number];
};
export async function searchWorkspaceFiles(
  owner: WorkspaceRoot,
  query: string,
  options: SearchOptions,
) {
  const hits = await invoke<WorkspaceSearchHit[]>("project_search_text", {
    ...location(owner, ""),
    query,
    workspaceOptions: options,
  });
  // Do not reinterpret them in another worktree or show their matching lines.
  if (
    hits.some(
      (row) =>
        !validRelative(row.path) ||
        !Number.isSafeInteger(row.column) ||
        row.column < 1 ||
        !Number.isSafeInteger(row.line) ||
        row.line < 1,
    )
  ) {
    throw new Error("This host could not verify workspace search results.");
  }
  return hits;
}

// Link targets stay checkout-relative. A link in docs/ may use ../README.md
// but neither decoded traversal nor an absolute URI can leave that checkout.
export function workspaceLinkTarget(source: string, href: string): FileTarget | null {
  if (!validRelative(source)) return null;
  let path;
  try {
    path = decodeURIComponent(href.split(/[?#]/, 1)[0]);
  } catch {
    return null;
  }
  if (!path || path.startsWith("/") || path.includes("\\") || path.endsWith("/")) return null;
  const parts = source.split("/").slice(0, -1);
  for (const segment of path.split("/")) {
    if (segment === ".") continue;
    if (segment === "..") {
      if (!parts.length) return null;
      parts.pop();
    } else if (!validPart(segment)) return null;
    else parts.push(segment);
  }
  const relative = parts.join("/");
  if (!validRelative(relative)) return null;
  const match = /#L([1-9]\d{0,7})(?:C([1-9]\d{0,7}))?$/.exec(href);
  return match
    ? { relative, line: Number(match[1]), column: match[2] ? Number(match[2]) : undefined }
    : { relative };
}

/** What is in a file now, or nothing when it can't be read or isn't text to show. */
export async function readFileText(
  owner: WorkspaceRoot,
  relative: string,
): Promise<FileText | undefined> {
  try {
    const file = await readWorkspaceVersion(owner, relative);
    if (file.kind !== "text" || file.text === null || file.truncated) return undefined;
    return { text: file.text.replace(/\r\n/g, "\n"), crlf: file.text.includes("\r\n") };
  } catch {
    // Being unable to read a file isn't the same as the file being gone.
    const parts = relative.split("/");
    for (const [index, name] of parts.entries()) {
      const entries = await listWorkspaceDirectory(owner, parts.slice(0, index).join("/")).catch(
        () => undefined,
      );
      if (!entries) return undefined;
      if (!entries.some((entry) => entry.name === name)) return { text: null, crlf: false };
    }
    return undefined;
  }
}
