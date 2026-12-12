import type { ReactNode } from "react";
import type { FramedPageColumn } from "@misty/ui";
import type { Space, SpaceMember } from "@/features/spaces/api/dto/entities";
import type { SpaceConversation } from "@/features/spaces/api/dto/conversation_types";
import { ChatMemberList } from "./components/ChatMemberList";
import { ChatPinnedHeader, ChatPinnedList } from "./components/ChatPinnedList";
import { useChatSidePanel } from "./chat_side_panel_store";
import { hideChatMembers } from "./sidebar/chat_sidebar_preferences";

export function chatSideColumn(props: {
  spaceId: string;
  conversationId: string;
  space?: Space;
  conversation?: SpaceConversation;
  currentUserId?: string;
  restricted: boolean;
  membersShown: boolean;
  dm?: { group: boolean; members?: ReactNode };
  search: { open: boolean; header: ReactNode; content: ReactNode };
  onCloseSearch?: () => void;
  thread: FramedPageColumn | null;
  pinnedOpen: boolean;
}): FramedPageColumn | null {
  if (props.search.open)
    return {
      id: "search",
      label: "Resize the search results",
      width: 400,
      narrow: "cover",
      header: props.search.header,
      content: props.search.content,
      touch: "push",
      onClose: props.onCloseSearch,
    };
  if (props.thread) return props.thread;
  if (props.pinnedOpen)
    return {
      id: "pinned",
      label: "Resize the pinned messages",
      width: 360,
      narrow: "cover",
      header: <ChatPinnedHeader spaceId={props.spaceId} conversationId={props.conversationId} />,
      content: <ChatPinnedList spaceId={props.spaceId} conversationId={props.conversationId} />,
      onClose: () => useChatSidePanel.getState().closePinned(),
    };
  if (!props.membersShown) return null;
  const { conversation } = props;
  const members = props.dm ? (
    (props.dm.members ?? null)
  ) : props.space ? (
    <ChatMemberList
      space={props.space}
      spaceId={props.spaceId}
      currentUserId={props.currentUserId}
      visibleTo={
        conversation && props.restricted
          ? (member: SpaceMember) =>
              conversation.participants.some((person) => person.user_id === member.user_id)
          : undefined
      }
    />
  ) : null;
  if (!members) return null;
  const profile = Boolean(props.dm && !props.dm.group);
  return {
    id: profile ? "profile" : "members",
    label: profile ? "Resize the profile" : "Resize the member list",
    width: profile ? 300 : 268,
    content: members,
    onClose: hideChatMembers,
  };
}
