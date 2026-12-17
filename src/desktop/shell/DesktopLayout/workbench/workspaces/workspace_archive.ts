import { confirmAction } from "@/shared/lib/confirm_action";
import { currentWorkspace, updateLocalWorkspace, type LocalWorkspaceEntry } from "./catalog";
import { canArchiveWorkspace } from "./files/workspace_drafts";

// Workbench removes the selection from its list and keeps the checkout intact.
export async function requestArchive(
  scope: string,
  active: LocalWorkspaceEntry,
  focused: () => boolean,
) {
  const valid = () => {
    const entry = currentWorkspace(scope, active.id);
    return (
      focused() &&
      entry?.name === active.name &&
      entry.projectId === active.projectId &&
      canArchiveWorkspace(scope, active.id)
    );
  };
  if (!valid()) return;
  const confirmed = await confirmAction(
    "Hide this workspace from Workbench? Its files, checkout and sessions will stay on this computer. Use Restore workspace to bring it back.",
    "Archive “" + active.name + "”?",
  );
  if (confirmed && valid()) updateLocalWorkspace(scope, active.id, { archived: true });
}
