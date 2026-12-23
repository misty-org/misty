import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceInvitation } from "@/features/spaces/api/dto/entities";
import { refreshSpaceResource, useSpaceResource } from "@/features/spaces/api/space_resource";

export { expiresLine, invitationName } from "@misty/work/spaces/invitations";

const invitationsPath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/invitations`;

const loadInvitations = (spaceId: string) => () =>
  spacesAPI.pendingInvitations(spaceId).then((result) => result.invitations);

export function useSpaceInvitations(spaceId: string, enabled: boolean) {
  return useSpaceResource<SpaceInvitation[]>(
    enabled ? invitationsPath(spaceId) : null,
    loadInvitations(spaceId),
  );
}

export function reloadSpaceInvitations(spaceId: string) {
  return refreshSpaceResource(invitationsPath(spaceId), loadInvitations(spaceId));
}
