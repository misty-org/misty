import { applyTextEdits, mergeTextThreeWay, StaleEditError } from "@/features/editor";
import type { CodeFileEdit } from "@/features/editor";
import { isChatEditorDirty } from "@/features/agents/project_repository";
import {
  documentKey,
  draftBytes,
  editFile,
  normalizedText,
  useWorkspaceDrafts,
  type EditorOwner,
} from "./workspace_drafts";
import { readWorkspaceVersion, saveWorkspaceFile, workspaceAbsolutePath } from "./workspace_files";

interface Planned {
  relative: string;
  raw: string;
  text: string;
  /** Changed in the editor, where the person saves it, instead of on disk. */
  open: boolean;
}

const draftOf = (owner: EditorOwner, relative: string) =>
  useWorkspaceDrafts.getState().drafts.get(documentKey(owner, relative));

async function plan(owner: EditorOwner, file: CodeFileEdit, name: string): Promise<Planned> {
  const { relative, edits } = file;
  const found = await readWorkspaceVersion(owner, relative);
  if (found.kind !== "text" || found.text === null || found.truncated)
    throw new Error(`Couldn’t read ${relative}, so nothing was changed.`);
  const raw = found.text;
  const disk = normalizedText(raw);
  const draft = draftOf(owner, relative);
  if (draft?.external || draft?.saving || draft?.serialized !== undefined)
    throw new Error(`Finish your edits in ${relative} first. Nothing was changed.`);
  if (isChatEditorDirty(workspaceAbsolutePath(owner, relative)))
    throw new Error(`${relative} has unsaved changes in the chat editor. Nothing was changed.`);
  const seen = file.seen ?? disk;
  let after: string;
  try {
    after = applyTextEdits(seen, edits, name);
  } catch (error) {
    if (!(error instanceof StaleEditError)) throw error;
    throw new Error(`${relative} changed in the meantime. Nothing was changed. Try again.`);
  }
  const merged = mergeTextThreeWay(seen, draft?.text ?? disk, after);
  if (merged.kind === "conflict")
    throw new Error(`Your edits in ${relative} are on the same lines. Nothing was changed.`);
  return { relative, raw, text: merged.merged, open: !!draft || file.seen !== undefined };
}

/**
 * Makes one change across files: all of it, or nothing. Files that are open change in the editor,
 * and the others on disk, unless they changed there since they were read.
 */
export async function applyWorkspaceEdits(
  owner: EditorOwner,
  files: readonly CodeFileEdit[],
  name: string,
): Promise<{ unsaved: number }> {
  const planned: Planned[] = [];
  for (const file of files) planned.push(await plan(owner, file, name));
  const before = new Map(
    planned.map(({ relative }) => [relative, draftOf(owner, relative)?.text] as const),
  );

  const written: { relative: string; raw: string; content: string }[] = [];
  const undo = async () => {
    const stuck: string[] = [];
    for (const { relative, raw, content } of written.reverse())
      await saveWorkspaceFile(owner, relative, content, raw).catch(() => stuck.push(relative));
    return stuck.length
      ? `These files keep the change: ${stuck.join(", ")}.`
      : "Nothing was changed.";
  };
  for (const { relative, raw, text, open } of planned) {
    if (open || text === normalizedText(raw)) continue;
    const content = draftBytes({ owner, relative, original: raw, text, saving: false }, raw);
    try {
      await saveWorkspaceFile(owner, relative, raw, content);
    } catch {
      throw new Error(`Couldn’t change ${relative}. ${await undo()}`);
    }
    written.push({ relative, raw, content });
  }
  // The person may have typed on while the other files were written.
  const typed = planned.find(
    ({ relative }) => draftOf(owner, relative)?.text !== before.get(relative),
  );
  if (typed) throw new Error(`${typed.relative} changed in the meantime. ${await undo()}`);
  let unsaved = 0;
  for (const { relative, raw, text, open } of planned) {
    if (!open) continue;
    editFile(owner, relative, raw, text);
    if (draftOf(owner, relative)) unsaved++;
  }
  return { unsaved };
}

/** A file as the person has it now, with what isn't saved yet. */
export async function currentText(owner: EditorOwner, relative: string) {
  const draft = draftOf(owner, relative);
  if (draft) return draft.text;
  const file = await readWorkspaceVersion(owner, relative);
  return file.kind === "text" && file.text !== null ? normalizedText(file.text) : undefined;
}
