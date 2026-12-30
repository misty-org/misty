import { spaceRequest } from "@/features/spaces";
import { createSharedWorkspaceAccessApi } from "@misty/work/spaces/shared_workspace_access";
import { createSharedWorkspacesApi } from "@misty/work/spaces/shared_workspaces";

export const sharedWorkspacesAPI = createSharedWorkspacesApi(spaceRequest);
export const sharedAccessAPI = createSharedWorkspaceAccessApi(spaceRequest);
