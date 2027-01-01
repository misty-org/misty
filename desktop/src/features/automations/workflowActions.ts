import { notify } from "@misty-ui/desktop";
import type { Workflow } from "@misty/agent-kit/workflows";
import { editorFor } from "./workflowEditor";
import { createWorkflow } from "./workflowFiles";
import { asWorkflow, emptyWorkflow } from "./workflowGraph";
import { askHost, attempt, readWorkflow, startRun } from "./workflowHost";
import { useListStore } from "./workflowLists";
import { openPlace } from "./workflowPaths";

/** Runs what is live now, without waiting for its time or for something to happen. */
export async function runNow(id: string): Promise<void> {
  const run = await attempt(() => startRun({ id, live: true }));
  if (run)
    notify({
      message: `${run.workflowName} is running`,
      action: { label: "Open", onSelect: () => openPlace({ view: "logs", id: run.id }) },
    });
}

/** While it is paused, nothing starts it by itself. */
export async function pauseWorkflow(id: string, paused: boolean): Promise<void> {
  await attempt(() => askHost("pause", { id, paused }));
}

/** A name no other workflow has. */
export function freeWorkflowName(wanted: string): string {
  const taken = new Set(
    (useListStore.getState().lists.overview?.workflows ?? []).map(({ name }) => name.toLowerCase()),
  );
  if (!taken.has(wanted.toLowerCase())) return wanted;
  let number = 2;
  while (taken.has(`${wanted} ${number}`.toLowerCase())) number += 1;
  return `${wanted} ${number}`;
}

/** Makes a workflow and opens it. */
export async function newWorkflow(
  made: Partial<Workflow> & { name: string } = { name: "New workflow" },
): Promise<string | undefined> {
  const id = await attempt(() => createWorkflow({ ...made, name: freeWorkflowName(made.name) }));
  if (id) openPlace({ view: "workflow", id });
  return id;
}

export async function duplicateWorkflow(id: string): Promise<void> {
  await editorFor(id).save();
  const old = await attempt(() => readWorkflow(id));
  if (old) await newWorkflow({ ...old, name: `${old.name} copy` });
}

/** Puts an older form of a workflow in its draft. The draft it had is one step back. */
export async function restoreDraft(id: string, old: Workflow): Promise<void> {
  await attempt(async () => {
    const editor = editorFor(id);
    await editor.save();
    if (!editor.store.getState().workflow) await editor.reload();
    const { workflow } = editor.store.getState();
    if (!workflow) throw new Error("That workflow is gone.");
    if (workflow.locked) throw new Error("Unlock the workflow first.");
    editor.change((now) => ({ ...asWorkflow(old, now), name: now.name }));
    openPlace({ view: "workflow", id });
  });
}

export async function renameWorkflow(id: string, name: string): Promise<void> {
  const editor = editorFor(id);
  if (editor.store.getState().workflow) {
    await editor.save();
    editor.store.setState((state) => ({ workflow: state.workflow && { ...state.workflow, name } }));
  }
  const workflow = await readWorkflow(id);
  const saved = await askHost<{ updatedAt: number }>("save", { workflow: { ...workflow, name } });
  editor.store.setState((state) => ({
    workflow: state.workflow && { ...state.workflow, updatedAt: saved.updatedAt },
  }));
}

/** Makes workflows from files that were exported. */
export async function importWorkflows(files: readonly File[]): Promise<void> {
  for (const file of files)
    await attempt(async () => {
      const read = JSON.parse(await file.text()) as Partial<Workflow>;
      const name = String(read.name || file.name.replace(/\.json$/i, ""));
      asWorkflow(read, emptyWorkflow(name));
      await newWorkflow({ ...read, name });
    });
}

export async function moveWorkflow(id: string, folder: string | null): Promise<void> {
  const editor = editorFor(id);
  await editor.save();
  const done = await attempt(() => askHost("place", { id, folder }).then(() => true));
  // An open editor saves the whole workflow, so it has to know the folder too.
  if (done)
    editor.store.setState((state) => ({
      workflow: state.workflow && { ...state.workflow, folderId: folder },
    }));
}
