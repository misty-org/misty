// Adapted from Orca 298e0587 useFileExplorerMoveDrop and
// file-explorer-batch-deletion. MIT © 2026 Lovecast Inc.
import type { PrepareWorkspaceFileMove } from "@misty/ui";
import { checkoutChanged } from "@/shared/lib/checkout_updates";
import type { EditorOwner } from "./workspace_drafts";
import { FileWriteRefusedError, type FileHistory } from "./file_explorer_undo";
import { beginEditorPathMove, type EditorMove } from "./editor_path_move";
import {
  capture,
  changed,
  checkPath,
  key,
  mutate,
  replayWriteError,
  requireMovable,
  retargetOpenEditors,
  verifySelection,
  writeError,
} from "./file_explorer_writes";
import { listWorkspaceDirectory, workspaceAbsolutePath } from "./workspace_files";

const parent = (relative: string) => relative.split("/").slice(0, -1).join("/");
const basename = (relative: string) => relative.split("/").at(-1)!;
const within = (folder: string, relative: string) =>
  folder ? folder + "/" + basename(relative) : basename(relative);

async function folderRevision(owner: EditorOwner, folder: string) {
  if (!folder) return;
  const matches = (await listWorkspaceDirectory(owner, parent(folder))).filter(
    (item) => key(item.name) === key(basename(folder)),
  );
  const revision = matches[0]?.mutationRevision;
  if (
    matches.length !== 1 ||
    !matches[0]?.isDir ||
    matches[0].name !== basename(folder) ||
    !revision
  )
    throw Error(changed);
  return revision;
}

function rememberMove(
  owner: EditorOwner,
  history: FileHistory,
  mark: number,
  item: { relative: string; expected: string },
  destination: string,
  token: string | null,
  stillHere: () => boolean,
) {
  if (!token || !stillHere()) {
    history.dropFileExplorerHistoryThrough(mark);
    return;
  }
  const receipt = history.cursor(item.expected);
  receipt.current = token;
  const moved = within(destination, item.relative);
  async function replay(from: string, to: string) {
    const guard = () => {
      if (!stillHere())
        throw new FileWriteRefusedError("Return to the original workspace before trying again.");
      try {
        requireMovable(owner, from, to);
      } catch {
        throw new FileWriteRefusedError("Save and close affected files before trying again.");
      }
    };
    guard();
    const dir = parent(to);
    let expected: string | undefined;
    try {
      expected = await folderRevision(owner, dir);
    } catch (error) {
      throw error instanceof FileWriteRefusedError
        ? error
        : new FileWriteRefusedError(error instanceof Error ? error.message : changed);
    }
    guard();
    const release = beginEditorPathMove([
      workspaceAbsolutePath(owner, from),
      workspaceAbsolutePath(owner, to),
    ]);
    let result;
    try {
      result = await mutate(owner, {
        action: "move",
        items: [{ relative: from, expected: receipt.current }],
        destination: dir,
        destinationExpected: expected,
      });
      if (!result.error && result.revisions.length === 1) {
        retargetOpenEditors(owner, [{ from, to }]);
      }
    } catch (error) {
      throw replayWriteError(error);
    } finally {
      release();
    }
    checkoutChanged(owner.root);
    if (result.error) throw replayWriteError(Error(result.error));
    const revision = result.revisions[0];
    if (!revision) history.clearFileExplorerUndoHistory();
    receipt.current = revision ?? "";
  }
  history.commitFileExplorerOp(mark, {
    receipt,
    undo: () => replay(moved, item.relative),
    redo: () => replay(item.relative, moved),
  });
}

export function prepareExplorerMove(
  owner: EditorOwner,
  version: number,
  history: FileHistory,
): PrepareWorkspaceFileMove {
  return (items) => {
    const { current, stillHere } = capture(owner, version);
    const rows = items.map((row) => ({ ...row }));
    let used = false;
    return async (destination, destinationExpected) => {
      const check = () => {
        if (!current()) throw Error("The workspace changed. Reopen the file menu.");
      };
      check();
      if (used) throw Error("Review a new selection to continue.");
      used = true;
      if (!rows.length || rows.length > 50) throw Error("Choose up to 50 items.");
      if (destination) checkPath(destination);
      const dir = key(destination);
      const seen = new Set<string>();
      for (const row of rows) {
        checkPath(row.relative);
        const path = key(row.relative);
        if (!row.expected?.trim() || seen.has(path)) throw Error(changed);
        if (dir === path || dir.startsWith(path + "/"))
          throw Error("A folder can’t move into itself or its subfolders.");
        seen.add(path);
      }
      const roots = rows.filter(
        (row) =>
          !rows.some((other) => other.isDir && row.relative.startsWith(other.relative + "/")),
      );
      const names = new Set<string>();
      const requests = roots.map((row) => {
        const name = key(basename(row.relative));
        if (names.has(name) || dir === key(parent(row.relative)))
          throw Error("Choose distinct names and a different folder.");
        names.add(name);
        return { relative: row.relative, expected: row.expected! };
      });
      const checkEdits = () => {
        check();
        for (const item of requests) {
          requireMovable(owner, item.relative, within(destination, item.relative));
        }
      };
      checkEdits();
      await verifySelection(owner, rows, check);
      if ((await folderRevision(owner, destination)) !== destinationExpected) throw Error(changed);
      check();
      const existing = await listWorkspaceDirectory(owner, destination);
      if (existing.some((item) => names.has(key(item.name))))
        throw Error("An item with that name already exists.");
      checkEdits();
      const mark = history.getFileExplorerHistoryMark();
      const release = beginEditorPathMove(
        requests.flatMap((item) => [
          workspaceAbsolutePath(owner, item.relative),
          workspaceAbsolutePath(owner, within(destination, item.relative)),
        ]),
      );
      try {
        const result = await mutate(owner, {
          action: "move",
          items: requests,
          destination,
          destinationExpected,
        });
        const confirmed: EditorMove[] = [];
        for (const [index, token] of result.revisions.entries()) {
          const item = requests[index]!;
          confirmed.push({ from: item.relative, to: within(destination, item.relative) });
          rememberMove(owner, history, mark, item, destination, token, stillHere);
        }
        if (confirmed.length) retargetOpenEditors(owner, confirmed);
        if (result.error || result.revisions.length !== requests.length) {
          throw Error(
            result.revisions.length +
              " of " +
              requests.length +
              " moves confirmed. " +
              writeError(result.error).message,
          );
        }
      } finally {
        release();
        checkoutChanged(owner.root);
      }
    };
  };
}
