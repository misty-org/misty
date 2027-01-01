import { spaceRequest } from "@features/spaces";
import { createSharedWorkspaceAccessApi } from "@misty/together/sharedWorkspaceAccess";
import { createSharedWorkspacesApi } from "@misty/together/sharedWorkspaces";

export const sharedWorkspacesAPI = createSharedWorkspacesApi(spaceRequest);
export const sharedAccessAPI = createSharedWorkspaceAccessApi(spaceRequest);
