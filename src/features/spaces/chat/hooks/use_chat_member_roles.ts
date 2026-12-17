import { useMemo } from "react";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { spaceCan, useMemberColors, useSpaceRoles } from "@/features/spaces/roles/use_space_roles";
import { isPrivateChannel } from "@/features/spaces/chat/sidebar/conversation_groups";

export function useChatMemberRoles(
  spaceId: string,
  userId: string | undefined,
  conversation?: SpaceConversation | null,
) {
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  const roles = useSpaceRoles(spaceId);
  const myRoleIds = useSpacesStore(
    (state) => state.membersBySpace[spaceId]?.find((member) => member.user_id === userId)?.role_ids,
  );
  const mentionableRoles = useMemo(() => {
    if (space?.is_personal) return [];
    const anyRole = space?.role === "owner" || spaceCan(space, "administrator");
    return (roles ?? []).filter((role) => !role.is_default && (role.mentionable || anyRole));
  }, [roles, space]);
  const memberColors = useMemberColors(spaceId);
  const defaultRoleId = roles?.find((role) => role.is_default)?.id;
  const privateChannel = Boolean(conversation && isPrivateChannel(conversation, defaultRoleId));
  const canManageMessages = conversation?.permissions
    ? conversation.permissions.includes("messages.manage") ||
      spaceCan(space, "administrator") ||
      space?.role === "owner"
    : spaceCan(space, "messages.manage");
  return { space, myRoleIds, mentionableRoles, memberColors, privateChannel, canManageMessages };
}
