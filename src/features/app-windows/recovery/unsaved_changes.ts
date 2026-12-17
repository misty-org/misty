import { notify } from "@misty/ui";
import { invoke } from "@/native/invoke";

// One native close guard for Workbench files and workflow definitions.
// Serialize transitions and send only the aggregate flag across the bridge.
let queue = Promise.resolve();
// Workbench edits and ordinary recovery have independent owners. Saving one
// file must never clear a different view, another draft or the T3 close guard.
const fileDrafts = new Map<string, string>();
export function setWorkspaceFileDirty(document: string, viewId: string, dirty: boolean) {
  const before = hasWorkspaceFileChanges();
  if (dirty) fileDrafts.set(document, viewId);
  else fileDrafts.delete(document);
  const after = hasWorkspaceFileChanges();
  if (before === after) return;
  queue = queue.then(async () => {
    try {
      await invoke("project_workspace_dirty", { dirty: after });
    } catch {
      if (after && hasWorkspaceFileChanges())
        notify({
          tone: "error",
          message:
            "Misty couldn’t protect this window from closing. Save your edits before leaving.",
        });
    }
  });
}
export function hasWorkspaceFileChanges() {
  return fileDrafts.size > 0;
}
export function hasOtherWorkspaceFileChanges(document: string) {
  return fileDrafts.size > (fileDrafts.has(document) ? 1 : 0);
}
const unsaved = new Set<string>();
let updating = false;
export function workspaceViewHasUnsavedChanges(viewId: string) {
  return unsaved.has(viewId) || [...fileDrafts.values()].includes(viewId);
}
export function reloadBlocked() {
  return updating || unsaved.size > 0 || hasWorkspaceFileChanges();
}
export function reserveMistyUpdate() {
  if (unsaved.size || hasWorkspaceFileChanges())
    throw new Error("Save your changes before installing the Misty update.");
  if (updating) throw new Error("Wait for the current update to finish.");
  updating = true;
  return () => {
    updating = false;
  };
}
