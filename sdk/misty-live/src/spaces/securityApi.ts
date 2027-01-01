import type { SpaceRequest } from "@misty/core/request";

export interface SpaceSecurity {
  approve_joins: boolean;
  require_second_factor: boolean;
}

const securityPath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/security`;

/** Who may open a Space, and who waits to be let in. */
export const createSpaceSecurityAPI = (request: SpaceRequest) => ({
  get: (spaceId: string) => request<SpaceSecurity>(securityPath(spaceId)),
  set: (spaceId: string, settings: SpaceSecurity) =>
    request<SpaceSecurity>(securityPath(spaceId), {
      method: "PUT",
      body: JSON.stringify(settings),
    }),
});

export interface SpaceJoinRequest {
  user_id: string;
  name: string;
  avatar_version: number;
  invited_by_user_id: string;
  invited_by_name: string;
  created_at: string;
}

const joinRequestsPath = (spaceId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/join-requests`;

export const createJoinRequestsAPI = (request: SpaceRequest) => ({
  list: (spaceId: string) =>
    request<{ requests?: SpaceJoinRequest[] } | undefined>(joinRequestsPath(spaceId)).then(
      (result) => (Array.isArray(result?.requests) ? result.requests : []),
    ),
  decide: (spaceId: string, userId: string, approve: boolean) =>
    request(`${joinRequestsPath(spaceId)}/${encodeURIComponent(userId)}`, {
      method: "POST",
      body: JSON.stringify({ approve }),
    }),
});
