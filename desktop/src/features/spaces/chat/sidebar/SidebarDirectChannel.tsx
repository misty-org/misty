import type { ReactNode } from "react";
import { CountMark, NavRow, NavRowLabel, PresenceFace } from "@misty-ui/desktop";
import {
  ChatAvatar,
  conversationName,
  directPeer,
  useMemberPicture,
  useSpacesStore,
  type SpaceConversation,
} from "@/features/spaces";
import { avatarOutline } from "@/shared/lib/avatarDecoration";
import { useAccountPresence } from "@/shared/lib/accountPresence";
import { faceSlotClass } from "./styles";

export function SidebarDirectChannel(props: {
  spaceId: string;
  conversation: SpaceConversation;
  me?: string;
  here: boolean;
  muted: boolean;
  menu(row: ReactNode): ReactNode;
  onOpen(event: React.MouseEvent): void;
}) {
  const { conversation } = props;
  const peer = directPeer(conversation, props.me);
  const peerId = peer?.user_id ?? conversation.left_user_id ?? "";
  const member = useSpacesStore((state) =>
    state.membersBySpace[props.spaceId]?.find((item) => item.user_id === peerId),
  );
  const presence = useAccountPresence((state) => state.byUser[peerId]);
  const picture = useMemberPicture(peerId, member?.avatar_version ?? 0, member?.portrait_slot);
  const name = conversationName(conversation, props.me);
  const left = Boolean(conversation.left_at);
  const unread = props.muted ? 0 : (conversation.unread_count ?? 0);
  const face = (
    <ChatAvatar
      id={peerId || conversation.id}
      name={name}
      size="xs"
      src={picture ?? undefined}
      outline={avatarOutline(member?.avatar_decoration)}
    />
  );
  return props.menu(
    <NavRow
      face
      current={props.here}
      muted={props.muted || left}
      className="gap-(--ui-row-gap)"
      onClick={props.onOpen}
    >
      <span className={faceSlotClass}>
        {left ? (
          face
        ) : (
          <PresenceFace presence={presence ?? "offline"} face="xs">
            {face}
          </PresenceFace>
        )}
      </span>
      <NavRowLabel bright={!left && (unread > 0 || props.here)} className="min-w-0 flex-1">
        {name}
      </NavRowLabel>
      <CountMark count={unread} label={`${unread} unread`} />
    </NavRow>,
  );
}
