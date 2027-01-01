import { spaceRequest } from "@features/spaces";
import { createSharedWorkspaceAccessApi } from "@misty/live/spaces/sharedWorkspaceAccess";
import { createSharedWorkspacesApi } from "@misty/live/spaces/sharedWorkspaces";

export const sharedWorkspacesAPI = createSharedWorkspacesApi(spaceRequest);
export const sharedAccessAPI = createSharedWorkspaceAccessApi(spaceRequest);
