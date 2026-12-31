import { create } from "zustand";
import { notify } from "@misty-ui/desktop";
import { carryChange } from "@misty/work/project/threeWayMerge";
import { isOfflineError, onHostBack } from "@/features/remote-projects";
import { normalizedText, withLineEndings } from "@misty/work/project/fileText";
import { hostOf } from "@misty/work/project/remoteFolder";
import { setWorkspaceFileDirty } from "@/features/app-windows";
import { isChatEditorDirty } from "@/features/agents/projectRepository";
import { movingPath } from "./editorPathMove";
import {
  readWorkspaceVersion,
  saveWorkspaceFile,
  workspaceAbsolutePath,
  type WorkspaceRoot,
} from "./workspaceFilesHelpers";

export { normalizedText };

export interface EditorOwner extends WorkspaceRoot {
  scope: string;
  workspaceId: string;
  viewId: string;
}
export interface Draft {
  owner: EditorOwner;
  relative: string;
  original: string;
  text: string;
  /** Exact serialized table bytes, including BOM and per-record line endings. */
  serialized?: string;
  saving: boolean;
  error?: string;
  external?: boolean;
  /** True when a save could not complete because a remote computer or SSH server is offline. */
  waitingOffline?: boolean;
}
export const useWorkspaceDrafts = create<{ drafts: ReadonlyMap<string, Draft> }>(() => ({
  drafts: new Map(),
}));

/**
 * Per-view key when `relative` is empty (used for per-view tab/navigation memory).
 * Shared workspace-file key when `relative` is non-empty, so Work, Editor, and split
 * code panes all edit and save the exact same draft without duplicating buffers.
 */
export function documentKey(owner: EditorOwner, relative: string) {
  if (!relative) {
    return JSON.stringify([
      owner.scope,
      owner.workspaceId,
      owner.viewId,
      owner.account,
      owner.root,
      "",
    ]);
  }
  return JSON.stringify([owner.scope, owner.workspaceId, owner.account, owner.root, relative]);
}
function current(key: string) {
  return useWorkspaceDrafts.getState().drafts.get(key);
}
/** What isn't saved yet of a file, by its absolute path. */
export const draftAt = (path: string) =>
  [...useWorkspaceDrafts.getState().drafts.values()].find(
    (draft) => workspaceAbsolutePath(draft.owner, draft.relative) === path,
  );
export function pendingPaths(drafts: ReadonlyMap<string, Draft>, owner: EditorOwner) {
  return [...drafts.values()]
    .filter(
      (draft) => documentKey(draft.owner, draft.relative) === documentKey(owner, draft.relative),
    )
    .map((draft) => draft.relative);
}
function change(owner: EditorOwner, relative: string, next: Draft | undefined) {
  const key = documentKey(owner, relative);
  const previous = useWorkspaceDrafts.getState().drafts;
  const drafts = new Map(previous);
  if (next) drafts.set(key, next);
  else drafts.delete(key);
  if (previous.has(key) !== drafts.has(key)) setWorkspaceFileDirty(key, owner.viewId, !!next);
  useWorkspaceDrafts.setState({ drafts });
}
export function draftBytes(draft: Draft, base = draft.original) {
  if (draft.serialized !== undefined) return draft.serialized;
  return withLineEndings(draft.text, base);
}

export function editFile(
  owner: EditorOwner,
  relative: string,
  original: string,
  text: string,
  serialized?: string,
) {
  if (movingPath(workspaceAbsolutePath(owner, relative))) return;
  const previous = current(documentKey(owner, relative));
  const base = previous?.original ?? original;
  const saving = previous?.saving ?? false;
  change(
    owner,
    relative,
    !saving &&
      !previous?.external &&
      (serialized === undefined ? text === normalizedText(base) : serialized === base)
      ? undefined
      : {
          owner,
          relative,
          original: base,
          text,
          ...(serialized !== undefined ? { serialized } : {}),
          saving,
          error: previous?.error,
          external: previous?.external,
          waitingOffline: previous?.waitingOffline,
        },
  );
}
export function discardFile(owner: EditorOwner, relative: string) {
  const draft = current(documentKey(owner, relative));
  if (draft?.saving) return false;
  change(owner, relative, undefined);
  return true;
}
// A file can be remounted in the same view while its save is in flight.
// Publish the committed base only to that document, never to another editor.
const saved = new Map<string, Set<(content: string) => void>>();
export function onFileSaved(
  owner: EditorOwner,
  relative: string,
  listener: (content: string) => void,
) {
  const key = documentKey(owner, relative);
  const listeners = saved.get(key) ?? new Set();
  listeners.add(listener);
  saved.set(key, listeners);
  return () => {
    listeners.delete(listener);
    if (!listeners.size) saved.delete(key);
  };
}

const anySaved = new Set<(path: string, text: string) => void>();
/** Hears about every file saved from this window, by its absolute path. */
export function onAnyFileSaved(listener: (path: string, text: string) => void) {
  anySaved.add(listener);
  return () => void anySaved.delete(listener);
}

// Only a verified reread may update the comparison state. Never move the
// draft's original baseline without an explicit Keep my edits or a clean 3-way auto-merge.
export function markDiskState(owner: EditorOwner, relative: string, raw: string | null) {
  const draft = current(documentKey(owner, relative));
  if (!draft || draft.saving) return;
  const external = raw !== draft.original;
  if (!!draft.external !== external) change(owner, relative, { ...draft, external });
}

/**
 * Applies a clean 3-way automatic merge of unsaved typing with an incoming disk edit, advancing
 * the draft's disk baseline without losing local typing or opening the conflict view.
 */
export function applyAutoMerge(
  owner: EditorOwner,
  relative: string,
  newDiskOriginal: string,
  mergedText: string,
) {
  const draft = current(documentKey(owner, relative));
  if (!draft || draft.saving) return false;
  const sameAsDisk = normalizedText(newDiskOriginal) === normalizedText(mergedText);
  change(
    owner,
    relative,
    sameAsDisk
      ? undefined
      : {
          ...draft,
          original: newDiskOriginal,
          text: normalizedText(mergedText),
          external: false,
          error: undefined,
        },
  );
  return true;
}

export function resolveDraft(draft: Draft, raw: string, keep: boolean) {
  const { owner, relative } = draft;
  if (current(documentKey(owner, relative)) !== draft || draft.saving) return false;
  change(
    owner,
    relative,
    keep &&
      (draft.serialized !== undefined
        ? draft.serialized !== raw
        : draft.text !== normalizedText(raw))
      ? {
          owner,
          relative,
          original: raw,
          text: draft.text,
          ...(draft.serialized !== undefined ? { serialized: draft.serialized } : {}),
          saving: false,
        }
      : undefined,
  );
  return true;
}

let stopWaiting: (() => void) | undefined;

/** Saves the files that couldn't be saved while their computer was away, and no others. */
function saveWaiting(hostId: string) {
  for (const draft of useWorkspaceDrafts.getState().drafts.values())
    if (draft.waitingOffline && !draft.saving && hostOf(draft.owner.root) === hostId)
      void saveFile(draft.owner, draft.relative);
}

export async function saveFile(
  owner: EditorOwner,
  relative: string,
  reviewed?: {
    draft: Draft;
    disk: string;
    /** Saves this instead of the whole draft. */
    text?: string;
  },
) {
  const key = documentKey(owner, relative);
  const draft = current(key);
  if (!draft || draft.saving || (reviewed ? reviewed.draft !== draft : draft.external)) return;
  const original = reviewed?.disk ?? draft.original;
  change(owner, relative, { ...draft, saving: true, error: undefined });
  try {
    const absolute = workspaceAbsolutePath(owner, relative);
    if (movingPath(absolute)) throw new Error("Wait for the file move to finish before saving.");
    if (isChatEditorDirty(absolute))
      throw new Error(
        "This file has unsaved changes in the chat editor. Finish those edits first.",
      );
    const content =
      reviewed?.text === undefined
        ? draftBytes(draft, original)
        : draftBytes({ ...draft, text: reviewed.text, serialized: undefined }, original);
    await saveWorkspaceFile(owner, relative, original, content);
    for (const listener of saved.get(key) ?? []) listener(content);
    for (const listener of anySaved) listener(absolute, normalizedText(content));
    const latest = current(key);
    change(
      owner,
      relative,
      latest &&
        (latest.serialized !== draft.serialized || latest.text !== (reviewed?.text ?? draft.text))
        ? { ...latest, original: content, saving: false, external: false }
        : undefined,
    );
    return content;
  } catch (cause) {
    const latest = current(key);
    if (latest) {
      const offline = isOfflineError(cause);
      // The host's own revision check decides whether the file is still what was edited.
      if (offline) stopWaiting ??= onHostBack(saveWaiting);
      change(owner, relative, {
        ...latest,
        saving: false,
        waitingOffline: offline,
        error: offline
          ? "Computer is offline. Your edits are safe here and waiting to save."
          : typeof cause === "string"
            ? cause
            : cause instanceof Error
              ? cause.message
              : "Couldn't save this file.",
      });
    }
  }
}

function whenSaved(key: string) {
  return new Promise<void>((resolve) => {
    const done = () => !current(key)?.saving;
    if (done()) return resolve();
    const stop = useWorkspaceDrafts.subscribe(() => {
      if (!done()) return;
      stop();
      resolve();
    });
  });
}

/**
 * Changes a file on disk from `before` to `after`, as the editor shows it. Other edits that aren't
 * saved yet stay unsaved, and what changed on disk in the meantime stays there.
 */
export async function changeOnDisk(
  owner: EditorOwner,
  relative: string,
  before: string,
  after: string,
) {
  const key = documentKey(owner, relative);
  await whenSaved(key);
  if (current(key)?.external)
    throw new Error("This file also changed on disk. Compare the two versions first.");
  const file = await readWorkspaceVersion(owner, relative);
  if (file.kind !== "text" || file.text === null || file.truncated)
    throw new Error("Couldn’t read this file. Nothing was changed.");
  const raw = file.text;
  const disk = normalizedText(raw);
  const shown = current(key)?.text ?? disk;
  if (shown !== after) editFile(owner, relative, raw, carryChange(shown, before, after));
  const text = disk === before ? after : carryChange(disk, before, after);
  const draft = current(key);
  if (!draft || text === disk) return;
  if (draft.original !== raw)
    throw new Error("This file changed again. Your edits are kept; try once more.");
  await saveFile(owner, relative, { draft, disk: raw, text });
  const error = current(key)?.error;
  if (error) throw new Error(error);
}

export function canArchiveWorkspace(scope: string, workspaceId: string) {
  if (!hasWorkspaceDraft(scope, workspaceId)) return true;
  notify({ message: "Save or discard your edits before archiving this workspace." });
  return false;
}

function hasWorkspaceDraft(scope: string, workspaceId: string) {
  return Array.from(useWorkspaceDrafts.getState().drafts.values()).some(
    ({ owner }) => owner.scope === scope && owner.workspaceId === workspaceId,
  );
}

// Snapshot this view only. Never write an edit the user made after Save all
// was pressed, or overwrite another save while awaiting the previous file.
export async function saveAllFiles(owner: EditorOwner) {
  const snapshot = useWorkspaceDrafts.getState().drafts;
  const paths = pendingPaths(snapshot, owner);
  const failed: string[] = [];
  for (const relative of paths) {
    const key = documentKey(owner, relative);
    const draft = snapshot.get(key);
    if (!draft || draft.saving || current(key) !== draft) continue;
    await saveFile(owner, relative);
    if (current(key)?.error || current(key)?.external) failed.push(relative);
  }
  return failed;
}
