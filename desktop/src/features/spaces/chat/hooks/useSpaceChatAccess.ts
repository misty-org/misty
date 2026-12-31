import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { spaceCan, useSpaceRoles } from "@/features/spaces/roles/useSpaceRoles";
import {
  previewRolePermissions,
  usePreviewRoleId,
} from "@/features/spaces/roles/rolePreviewStore";
import type { Space, SpaceConversation, SpacePermission } from "@/features/spaces/api/dto/entities";

export interface SpaceChatAccess {
  activeSpace: Space | undefined;
  canWriteMessages: boolean;
  canUploadAttachments: boolean;
  canReact: boolean;
  canCreateThreads: boolean;
  canCreatePrivateThreads: boolean;
  canManageThreads: boolean;
  canMentionEveryone: boolean;
  isOwner: boolean;
}

export function chatAccess(
  space: Space | undefined,
  conversation: Pick<SpaceConversation, "permissions" | "overwrites"> | undefined,
  referenceOnly: boolean,
  previewPerms?: ReadonlySet<SpacePermission> | null,
): SpaceChatAccess {
  const has = (permission: SpacePermission) => {
    if (referenceOnly) return false;
    if (previewPerms) return previewPerms.has("administrator") || previewPerms.has(permission);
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
    canCreatePrivateThreads: write && has("threads.create") && has("threads.private"),
    canManageThreads: has("threads.manage") || has("messages.manage") || has("administrator"),
    canMentionEveryone: write && (has("messages.mention_everyone") || has("administrator")),
    isOwner: previewPerms ? false : space?.role === "owner",
  };
}

export function useSpaceChatAccess(
  spaceId: string,
  conversation?: Pick<SpaceConversation, "permissions" | "overwrites">,
): SpaceChatAccess {
  const activeSpace = useSpacesStore((state) => state.spaces.find((space) => space.id === spaceId));
  const referenceOnly = useSpacesStore((state) => state.referenceOnly);
  const previewRoleId = usePreviewRoleId(spaceId);
  const roles = useSpaceRoles(previewRoleId ? spaceId : "");
  const previewPerms = previewRoleId
    ? previewRolePermissions(roles, previewRoleId, conversation?.overwrites)
    : null;
  return chatAccess(activeSpace, conversation, referenceOnly, previewPerms);
}
