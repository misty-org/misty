import type { LocalWorkspaceEntry } from "@misty/core/workspaces/workspaceList";
import { apiRequest } from "@api/client/request";

export {
  leaveSpaces,
  mergeWorkspaces,
  normalizeCatalog,
  putInSpace,
  validTrackerRef,
  type LocalWorkspaceEntry,
  type WorkspaceCatalog,
  workspaceIn,
  workspacesIn,
} from "@misty/core/workspaces/workspaceList";

export function fetchWorkMetadata<
  T extends { workspaces: LocalWorkspaceEntry[] } = { workspaces: LocalWorkspaceEntry[] },
>() {
  return apiRequest<T>("/me/work-sync");
}
