import { spaceRequest } from "@/features/spaces";
import { createSharedWorkspacesApi } from "@misty/work/spaces/shared_workspaces";

export const sharedWorkspacesAPI = createSharedWorkspacesApi(spaceRequest);
