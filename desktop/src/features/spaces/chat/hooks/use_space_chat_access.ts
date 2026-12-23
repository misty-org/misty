import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { spaceCan } from "@/features/spaces/roles/use_space_roles";
import type { Space, SpaceConversation, SpacePermission } from "@/features/spaces/api/dto/entities";

export interface SpaceChatAccess {
  activeSpace: Space | undefined;
  canWriteMessages: boolean;
  canUploadAttachments: boolean;
  canReact: boolean;
  canCreateThreads: boolean;
  isOwner: boolean;
}

export function chatAccess(
  space: Space | undefined,
  conversation: Pick<SpaceConversation, "permissions"> | undefined,
  referenceOnly: boolean,
): SpaceChatAccess {
  const has = (permission: SpacePermission) => {
    if (referenceOnly) return false;
    if (conversation?.permissions) return conversation.permissions.includes(permission);
    return spaceCan(space, permission);
  };
  const write = has("messages.write");
  return {
    activeSpace: space,
    canWriteMessages: write,
    canUploadAttachments: write && has("attachments.upload"),
    canReact: has("messages.react"),
    canCreateThreads: write && has("threads.create"),
    isOwner: space?.role === "owner",
  };
}

export function useSpaceChatAccess(
  spaceId: string,
  conversation?: Pick<SpaceConversation, "permissions">,
): SpaceChatAccess {
  const activeSpace = useSpacesStore((state) => state.spaces.find((space) => space.id === spaceId));
  const referenceOnly = useSpacesStore((state) => state.referenceOnly);
  return chatAccess(activeSpace, conversation, referenceOnly);
}
