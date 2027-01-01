import type { WorkspaceFileChoice } from "@misty-ui/desktop";
import { hasPendingChatEditsIn, isChatEditorDirty } from "@features/agents/projectRepository";
import { RemoteProjectError } from "@features/agents/remote-projects";
import { invoke } from "@api/native/invoke";
import {
  inside,
  movingPath,
  retargetHistories,
  sameCheckout,
  type EditorMove,
  type Retarget,
} from "./editorPathMove";
import type { EditorTabs } from "./editorTabs";
import { FileWriteRefusedError } from "./fileExplorerUndo";
import { useWorkspaceDrafts, type EditorOwner } from "./workspaceDrafts";
import { useFileTarget } from "./workspaceFileTarget";
import {
  listWorkspaceDirectory,
  validRelative,
  workspaceAbsolutePath,
} from "./workspaceFilesHelpers";
export type Request =
  | { action: "restoreTrash"; relative: string; receipt: string }
  | { action: "redoTrash"; relative: string; receipt: string; expected: string }
  | { action: "undoCreate"; relative: string; expected: string; directory: boolean }
  | { action: "createFile" | "createFolder"; relative: string }
  | { action: "rename"; relative: string; name: string; expected: string }
  | { action: "trash" | "duplicate"; relative: string; expected: string };

export const changed = "The item changed. Refresh the file tree and try again.";
const safeMessages = new Set([
  changed,
  "This item may contain secrets. It cannot be copied or moved here.",
  "This folder is too large to check safely.",
  "File history expired. Check the system Trash for the original.",
  "An item with that name already exists.",
  "There are too many copies already.",
  "This file may contain secrets. It cannot be duplicated here.",
  "Choose a file or folder inside this workspace.",
  "A linked project or nested repository cannot be moved from here.",
  "Save edits in your other Misty window before moving files.",
  "That workspace is no longer linked to this window.",
  "Couldn't change this item. Check its name and folder permissions.",
  "Couldn't move this item to the Trash.",
]);
const refusedMessages = new Set([
  "An item with that name already exists.",
  "Save edits in your other Misty window before moving files.",
]);

export function checkPath(relative: string) {
  if (!validRelative(relative) || /[\p{Cc}\p{Cf}]/u.test(relative))
    throw Error("Choose a file or folder inside this workspace.");
}

// Include every mounted Workbench editor in this window, even hidden views
// and overlapping authorized roots. The host separately checks other windows.
export const editors = new Map<
  EditorOwner,
  { tabs: EditorTabs; version: number; retarget?: Retarget; close?: (relative: string) => void }
>();
export function key(path: string) {
  return path.replaceAll("\\", "/").normalize("NFC").toLowerCase();
}
export function hasDirtyAt(absolute: string) {
  const path = key(absolute);
  const affected = (other: EditorOwner, file: string) => {
    const candidate = key(workspaceAbsolutePath(other, file));
    return candidate === path || candidate.startsWith(path + "/");
  };
  return (
    [...useWorkspaceDrafts.getState().drafts.values()].some((draft) =>
      affected(draft.owner, draft.relative),
    ) ||
    isChatEditorDirty(absolute) ||
    hasPendingChatEditsIn(absolute)
  );
}
function hasOpenTabAt(
  owner: EditorOwner,
  absolute: string,
  includeSameCheckout: boolean,
  excludeSameCheckoutFrom?: string,
) {
  const path = key(absolute);
  const affected = (other: EditorOwner, file: string) => {
    if (
      excludeSameCheckoutFrom !== undefined &&
      sameCheckout(owner, other) &&
      inside(excludeSameCheckoutFrom, file)
    )
      return false;
    const candidate = key(workspaceAbsolutePath(other, file));
    return candidate === path || candidate.startsWith(path + "/");
  };
  return [...editors].some(
    ([other, view]) =>
      (includeSameCheckout || !sameCheckout(owner, other)) &&
      view.tabs.files.some((file) => affected(other, file.relative)),
  );
}
export function requireClosed(owner: EditorOwner, relative: string) {
  const absolute = workspaceAbsolutePath(owner, relative);
  if (movingPath(absolute)) throw Error("Another move is already in progress for these files.");
  if (hasOpenTabAt(owner, absolute, true) || hasDirtyAt(absolute))
    throw Error("Save your edits and close the affected files before continuing.");
}
export function requireUndoCreatable(owner: EditorOwner, relative: string) {
  const absolute = workspaceAbsolutePath(owner, relative);
  if (movingPath(absolute)) throw Error("Another move is already in progress for these files.");
  if (hasOpenTabAt(owner, absolute, false) || hasDirtyAt(absolute))
    throw Error("Save your edits and close the affected files before continuing.");
}
export function closeCleanSameCheckoutTabs(owner: EditorOwner, relative: string) {
  for (const [other, view] of editors) {
    if (!sameCheckout(owner, other)) continue;
    if (!hasDirtyAt(workspaceAbsolutePath(other, relative))) view.close?.(relative);
  }
}
export function requireMovable(owner: EditorOwner, from: string, to: string) {
  const absFrom = workspaceAbsolutePath(owner, from);
  const absTo = workspaceAbsolutePath(owner, to);
  if (movingPath(absFrom) || movingPath(absTo))
    throw Error("Another move is already in progress for these files.");
  const caseOnly = key(absFrom) === key(absTo);
  if (
    hasDirtyAt(absFrom) ||
    hasDirtyAt(absTo) ||
    hasOpenTabAt(owner, absFrom, false) ||
    hasOpenTabAt(owner, absTo, true, caseOnly ? from : undefined)
  )
    throw Error("Save your edits and close the affected files before continuing.");
}
export function retargetOpenEditors(owner: EditorOwner, moves: readonly EditorMove[]) {
  if (!moves.length) return;
  const remapped = new WeakSet<object>();
  for (const [other, view] of editors) {
    if (sameCheckout(owner, other)) view.retarget?.(moves, remapped);
  }
  retargetHistories(owner, moves, remapped);
}

export type MoveRequest = {
  action: "move";
  items: { relative: string; expected: string }[];
  destination: string;
  destinationExpected?: string;
};
export type MoveResult = { revisions: (string | null)[]; error: string | null };
export function writeError(error: unknown) {
  // Another computer says why in words of its own, such as that it is offline.
  if (error instanceof RemoteProjectError) return error;
  const message = error instanceof Error ? error.message : String(error);
  return Error(
    safeMessages.has(message)
      ? message
      : "Couldn’t change this item. Refresh files and check desktop access.",
  );
}
export function replayWriteError(error: unknown) {
  if (error instanceof FileWriteRefusedError) return error;
  const message = error instanceof Error ? error.message : String(error);
  if (refusedMessages.has(message)) return new FileWriteRefusedError(message);
  return writeError(error);
}

export function mutate(owner: EditorOwner, request: Request): Promise<string | null>;
export function mutate(owner: EditorOwner, request: MoveRequest): Promise<MoveResult>;
export async function mutate(owner: EditorOwner, request: Request | MoveRequest) {
  try {
    return await invoke<string | null | MoveResult>("project_workspace_mutate", {
      account: owner.account,
      workspaceRoot: owner.root,
      request,
    });
  } catch (error) {
    throw writeError(error);
  }
}

export function capture(owner: EditorOwner, version: number) {
  const source = useFileTarget.getState().source;
  const stillHere = () =>
    !!source &&
    source === useFileTarget.getState().source &&
    source.viewId === owner.viewId &&
    source.account === owner.account &&
    source.scope === owner.scope &&
    source.id === owner.workspaceId &&
    source.root === owner.root &&
    editors.has(owner);
  const current = () => stillHere() && editors.get(owner)?.version === version;
  return { current, stillHere };
}

export async function verifySelection(
  owner: EditorOwner,
  rows: readonly WorkspaceFileChoice[],
  check: () => void,
) {
  const checked = new Map<string, Awaited<ReturnType<typeof listWorkspaceDirectory>>>();
  for (const row of rows) {
    const parent = row.relative.split("/").slice(0, -1).join("/");
    if (!checked.has(parent)) {
      const fresh = await listWorkspaceDirectory(owner, parent).catch(() => {
        throw Error(changed);
      });
      check();
      checked.set(parent, fresh);
    }
    const matches = checked
      .get(parent)!
      .filter((item) => key(item.name) === key(row.relative.split("/").at(-1)!));
    if (
      matches.length !== 1 ||
      matches[0]!.name !== row.relative.split("/").at(-1) ||
      matches[0]!.isDir !== row.isDir ||
      matches[0]!.mutationRevision !== row.expected
    )
      throw Error(changed);
  }
}
