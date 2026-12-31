import { FaceStack, type AvatarSize } from "@misty-ui/desktop";
import { ChatAvatar, useMemberPicture, useSpacesStore } from "@/features/spaces";
import { avatarOutline } from "@/shared/lib/avatarDecoration";
import type { SharedWorkspace } from "@misty/work/spaces/sharedWorkspaces";
import { byPresence, useSpacePeople } from "./sharedPeople";

/** One person's face, at the size of the row it stands in. */
export function SharedFace({
  spaceId,
  userId,
  size,
}: {
  spaceId: string;
  userId: string;
  size: AvatarSize;
}) {
  const member = useSpacesStore((state) =>
    state.membersBySpace[spaceId]?.find((item) => item.user_id === userId),
  );
  const picture = useMemberPicture(userId, member?.avatar_version ?? 0, member?.portrait_slot);
  return (
    <ChatAvatar
      id={userId}
      name={member?.name || "Someone"}
      size={size}
      src={picture ?? undefined}
      outline={avatarOutline(member?.avatar_decoration)}
    />
  );
}

/** Everyone in a shared workspace, on its row in the sidebar. */
export function MemberFaces({
  workspace,
  most = 3,
}: {
  workspace: SharedWorkspace;
  most?: number;
}) {
  const { nameOf } = useSpacePeople(workspace.space_id);
  const { members, online } = workspace;
  if (!members.length) return null;
  return (
    <FaceStack
      className="pr-1"
      most={most}
      people={byPresence(members, online).map(({ user_id: id }) => ({
        id,
        name: nameOf(id),
        face: <SharedFace spaceId={workspace.space_id} userId={id} size="xs" />,
      }))}
      label={members.length > most ? `+${members.length - most}` : ""}
    />
  );
}

/** Who is here now, in the workspace's bar. */
export function OnlineFaces({ workspace }: { workspace: SharedWorkspace }) {
  const { nameOf } = useSpacePeople(workspace.space_id);
  const online = workspace.members.filter((member) => workspace.online.includes(member.user_id));
  if (!online.length) return null;
  return (
    <FaceStack
      people={online.map(({ user_id: id }) => ({
        id,
        name: nameOf(id),
        face: <SharedFace spaceId={workspace.space_id} userId={id} size="sm" />,
      }))}
      label={`${online.length} online`}
    />
  );
}
