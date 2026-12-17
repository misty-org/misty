// Adapted from Orca useFileExplorerInlineInput, file-explorer-deletion-editors
// and file-explorer-paths. MIT, Copyright (c) 2026 Lovecast Inc.
import type { WorkspaceFileAction, WorkspaceFileTreeProps } from "@misty/ui";
import { checkoutChanged } from "@/shared/lib/checkout_updates";
import { FileWriteRefusedError, type FileHistory } from "./file_explorer_undo";
import type { EditorTabs, EditorTarget } from "./editor_tabs";

import { useLayoutEffect } from "react";
import type { EditorOwner } from "./workspace_drafts";
import { validRelative, workspaceAbsolutePath } from "./workspace_files";
import { confirmAction } from "@/shared/lib/confirm_action";
import { FileReplayCancelled } from "./file_explorer_undo";
import { beginEditorPathMove, type Retarget } from "./editor_path_move";
import {
  capture,
  changed,
  checkPath,
  closeCleanSameCheckoutTabs,
  editors,
  key,
  mutate,
  replayWriteError,
  requireClosed,
  requireMovable,
  requireUndoCreatable,
  retargetOpenEditors,
  verifySelection,
  type Request,
} from "./file_explorer_writes";

function nameWithin(parent: string, name: string) {
  if (
    !name ||
    name !== name.trim() ||
    name.includes("/") ||
    !validRelative(name) ||
    /[\p{Cc}\p{Cf}]/u.test(name)
  )
    throw Error("Enter one file or folder name without a path.");
  if (parent) checkPath(parent);
  return parent ? parent + "/" + name : name;
}

function requestFor(target: WorkspaceFileAction, name: string): Request {
  if ("parent" in target)
    return { action: target.action, relative: nameWithin(target.parent, name) };
  const { action, relative, expected } = target;
  checkPath(relative);
  if (typeof expected !== "string" || !expected.trim()) throw Error(changed);
  if (action === "trash" || action === "duplicate") return { action, relative, expected };
  return { action, relative, name: nameWithin("", name), expected };
}

function remember(
  owner: EditorOwner,
  history: FileHistory,
  mark: number,
  request: Request,
  result: string | null,
  stillHere: () => boolean,
) {
  // An old host or irreversible operation cannot authorize a replay.
  if (
    !result ||
    !stillHere() ||
    request.action === "restoreTrash" ||
    request.action === "redoTrash" ||
    request.action === "duplicate" ||
    request.action === "undoCreate"
  ) {
    history.dropFileExplorerHistoryThrough(mark);
    return;
  }
  const receipt = history.cursor("expected" in request ? request.expected : undefined);
  if (request.action === "trash") {
    // Orca useFileDeletion. Native snapshots stay local, keyed to this
    // account, window and exact path, and rotate after every successful redo.
    const { relative } = request;
    let saved = result;
    receipt.current = "";
    const guard = () => {
      if (!stillHere())
        throw new FileWriteRefusedError("Return to the original workspace before trying again.");
      try {
        requireClosed(owner, relative);
      } catch {
        throw new FileWriteRefusedError("Save and close affected files before trying again.");
      }
    };
    history.commitFileExplorerOp(mark, {
      receipt,
      async undo() {
        guard();
        let token: string | null;
        try {
          token = await mutate(owner, { action: "restoreTrash", relative, receipt: saved });
        } catch (error) {
          throw replayWriteError(error);
        }
        if (!token) history.clearFileExplorerUndoHistory();
        receipt.current = token ?? "";
        checkoutChanged(owner.root);
      },
      async redo() {
        guard();
        if (
          !(await confirmAction(
            "Move “" + relative + "” to the system Trash again?",
            "Move to Trash",
          ))
        ) {
          throw new FileReplayCancelled();
        }
        guard();
        let token: string | null;
        try {
          token = await mutate(owner, {
            action: "redoTrash",
            relative,
            expected: receipt.current,
            receipt: saved,
          });
        } catch (error) {
          throw replayWriteError(error);
        }
        if (!token) history.clearFileExplorerUndoHistory();
        saved = token ?? "";
        receipt.current = "";
        checkoutChanged(owner.root);
      },
    });
    return;
  }
  receipt.current = result;
  const path = request.relative;
  const parent = path.split("/").slice(0, -1).join("/");
  const previous = path.split("/").at(-1)!;
  const replay = async (command: Request) => {
    if (!stillHere() || !receipt.current)
      throw new FileWriteRefusedError("Return to the original workspace before trying again.");
    const renamed =
      command.action === "rename" ? nameWithin(parent, command.name) : undefined;
    try {
      if (renamed !== undefined) requireMovable(owner, command.relative, renamed);
      else if (command.action === "undoCreate") requireUndoCreatable(owner, command.relative);
      else requireClosed(owner, command.relative);
    } catch {
      throw new FileWriteRefusedError("Save and close affected files before trying again.");
    }
    const release =
      renamed !== undefined
        ? beginEditorPathMove([
            workspaceAbsolutePath(owner, command.relative),
            workspaceAbsolutePath(owner, renamed),
          ])
        : undefined;
    let token: string | null;
    try {
      token = await mutate(owner, command);
      if (renamed !== undefined) {
        retargetOpenEditors(owner, [{ from: command.relative, to: renamed }]);
      } else if (command.action === "undoCreate") {
        closeCleanSameCheckoutTabs(owner, command.relative);
      }
    } catch (error) {
      throw replayWriteError(error);
    } finally {
      release?.();
    }
    checkoutChanged(owner.root);
    if (command.action !== "undoCreate") {
      if (!token) {
        history.clearFileExplorerUndoHistory();
        return;
      }
      receipt.current = token;
    }
  };
  history.commitFileExplorerOp(mark, {
    receipt,
    undo: () =>
      request.action === "rename"
        ? replay({
            action: "rename",
            relative: nameWithin(parent, request.name),
            name: previous,
            expected: receipt.current,
          })
        : replay({
            action: "undoCreate",
            relative: path,
            directory: request.action === "createFolder",
            expected: receipt.current,
          }),
    redo: () =>
      replay(request.action === "rename" ? { ...request, expected: receipt.current } : request),
  });
}

export function useExplorerMutations(
  owner: EditorOwner,
  tabs: EditorTabs,
  open: (target: EditorTarget) => void,
  version: number,
  history?: FileHistory,
  retarget?: Retarget,
  close?: (relative: string) => void,
): NonNullable<WorkspaceFileTreeProps["prepareAction"]> {
  useLayoutEffect(() => {
    editors.set(owner, { tabs, version, retarget, close });
    return () => {
      editors.delete(owner);
    };
  }, [owner, tabs, version, retarget, close]);

  // Capture the source when the person opens the prompt. Do not retarget it
  // to a checkout that happened to become active before confirmation.
  return (target) => {
    const { current, stillHere } = capture(owner, version);
    let pending = false;
    return async (name) => {
      if (!current()) throw Error("The workspace changed. Reopen the file menu.");
      if (pending) throw Error("This change is already in progress.");
      const request = requestFor(target, name);
      const { relative } = request;
      if (request.action === "rename" && name === relative.split("/").at(-1)) return false;
      const renamed =
        request.action === "rename"
          ? nameWithin(relative.split("/").slice(0, -1).join("/"), name)
          : undefined;
      // Duplicate copies the reviewed version on disk. It does not move an
      // open editor or replace its pending edits.
      if (renamed !== undefined) requireMovable(owner, relative, renamed);
      else if (request.action !== "duplicate") requireClosed(owner, relative);

      pending = true;
      const mark = history?.getFileExplorerHistoryMark();
      const release =
        renamed !== undefined
          ? beginEditorPathMove([
              workspaceAbsolutePath(owner, relative),
              workspaceAbsolutePath(owner, renamed),
            ])
          : undefined;
      try {
        const token = await mutate(owner, request);
        if (renamed !== undefined) {
          retargetOpenEditors(owner, [{ from: relative, to: renamed }]);
        }
        if (history && mark !== undefined)
          remember(owner, history, mark, request, token, stillHere);
      } catch (error) {
        pending = false;
        throw error;
      } finally {
        release?.();
      }
      const live = current();
      if (live && request.action === "createFile") open({ relative });
      checkoutChanged(owner.root);
      return live;
    };
  };
}

// Orca's runBatchDeletion, adapted for Misty's per-item host receipts. A
// partial write is never retried automatically or represented as atomic.
export function prepareExplorerBatch(
  owner: EditorOwner,
  version: number,
  history: FileHistory,
  open: (target: EditorTarget) => void,
): NonNullable<WorkspaceFileTreeProps["prepareBatch"]> {
  return (action, items) => {
    const { current, stillHere } = capture(owner, version);
    const rows = items.map((row) => ({ ...row }));
    let used = false;
    const check = () => {
      if (!current()) throw Error("The workspace changed. Reopen the file menu.");
    };
    return async () => {
      check();
      if (used) throw Error("Review a new selection to continue.");
      used = true;
      const writing = action === "trash" || action === "duplicate";
      const limit = writing ? 50 : action === "open" ? 20 : 500;
      if (!rows.length || rows.length > limit) throw Error("Choose up to " + limit + " items.");
      const seen = new Set<string>();
      for (const row of rows) {
        checkPath(row.relative);
        const path = key(row.relative);
        if (seen.has(path) || (row.isDir && action === "open"))
          throw Error("Choose distinct files for this action.");
        seen.add(path);
      }
      if (action === "open") {
        for (const { relative } of rows) {
          check();
          open({ relative });
        }
        return;
      }
      if (action === "copyRelative" || action === "copyAbsolute") {
        const paths = rows.map(({ relative }) =>
          action === "copyRelative" ? relative : workspaceAbsolutePath(owner, relative),
        );
        await navigator.clipboard.writeText(paths.join("\n")).catch(() => {
          throw Error("Couldn’t copy the selected paths.");
        });
        return;
      }
      if (!writing) throw Error("Choose a supported file action.");
      // Check the entire selection before writing, including children whose
      // parent will be trashed. Do not substitute a newer file's revision.
      const requests = rows.map((row) => {
        if (!row.expected?.trim()) throw Error(changed);
        return { action, relative: row.relative, expected: row.expected };
      });
      const targets = requests.filter(
        (row) =>
          !rows.some((parent) => parent.isDir && row.relative.startsWith(parent.relative + "/")),
      );
      function checkEdits() {
        check();
        if (action === "trash") for (const target of targets) requireClosed(owner, target.relative);
      }
      checkEdits();
      await verifySelection(owner, rows, check);
      const mark = history.getFileExplorerHistoryMark();
      let attempted = false;
      let completed = 0;
      try {
        for (const request of targets) {
          checkEdits();
          attempted = true;
          const token = await mutate(owner, request);
          remember(owner, history, mark, request, token, stillHere);
          completed++;
        }
      } catch (cause) {
        const summary =
          completed +
          " of " +
          targets.length +
          " changes confirmed. Check the folder before retrying.";
        throw Error(summary + " " + (cause instanceof Error ? cause.message : changed));
      } finally {
        if (attempted) {
          if (completed !== targets.length) history.dropFileExplorerHistoryThrough(mark);
          checkoutChanged(owner.root);
        }
      }
    };
  };
}
