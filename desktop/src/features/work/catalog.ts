import type { LocalWorkspaceEntry } from "@misty/work/workspaces/workspace_list";
import { apiRequest } from "@/api/client/request";

export {
  MAX_SYNCED_ITEMS,
  leaveSpaces,
  mergeWorkspaces,
  normalizeCatalog,
  putInSpace,
  validId,
  validTrackerRef,
  type LocalWorkspaceEntry,
  type WorkspaceCatalog,
  workspaceIn,
  workspacesIn,
} from "@misty/work/workspaces/workspace_list";

export function fetchWorkMetadata<
  T extends { workspaces: LocalWorkspaceEntry[] } = { workspaces: LocalWorkspaceEntry[] },
>() {
  return apiRequest<T>("/me/work-sync");
}
