import { spaceRequest } from "@/features/spaces";
import { createSharedWorkspaceAccessApi } from "@misty/work/spaces/sharedWorkspaceAccess";
import { createSharedWorkspacesApi } from "@misty/work/spaces/sharedWorkspaces";

export const sharedWorkspacesAPI = createSharedWorkspacesApi(spaceRequest);
export const sharedAccessAPI = createSharedWorkspaceAccessApi(spaceRequest);
