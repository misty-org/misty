import { notify } from "@misty/ui";
import type { Workflow } from "@misty/workflows";
import { editorFor } from "./workflow_editor";
import { createWorkflow } from "./workflow_files";
import { asWorkflow, emptyWorkflow } from "./workflow_graph";
import { askHost, attempt, readWorkflow, startRun } from "./workflow_host";
import { useListStore } from "./workflow_lists";
import { openPlace } from "./workflow_paths";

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
