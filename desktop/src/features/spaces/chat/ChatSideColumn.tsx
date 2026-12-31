import type { ReactNode } from "react";
import type { FramedPageColumn } from "@misty-ui/desktop";
import type { Space } from "@/features/spaces/api/dto/entities";
import type { SpaceConversation } from "@misty/work/spaces/conversationTypes";
import { ChatMemberList } from "./components/ChatMemberList";
import { ChatPersonProfile, ChatPersonProfileHeader } from "./components/ChatPersonProfile";
import { ChatPinnedHeader, ChatPinnedList } from "./components/ChatPinnedList";
import { useChatSidePanel } from "./chatSidePanelStore";
import { hideChatMembers } from "./sidebar/chatSidebarPreferences";

export function chatSideColumn(props: {
  spaceId: string;
  conversationId: string;
  space?: Space;
  conversation?: SpaceConversation;
  currentUserId?: string;
  restricted: boolean;
  membersShown: boolean;
  dm?: { group: boolean; members?: ReactNode };
  thread: FramedPageColumn | null;
  threadsList?: FramedPageColumn | null;
  searchPanel?: FramedPageColumn | null;
  pinnedOpen: boolean;
  closePinned?: () => void;
  profileUserId?: string;
  profileFallbackName?: string;
  closeProfile?: () => void;
}): FramedPageColumn | null {
  if (props.thread) return props.thread;
  if (props.threadsList) return props.threadsList;
  if (props.searchPanel) return props.searchPanel;
  if (props.profileUserId) {
    const closeProfile = props.closeProfile ?? useChatSidePanel.getState().closeProfile;
    return {
      id: "profile",
      label: "Resize the profile",
      width: 300,
      narrow: "cover",
      header: <ChatPersonProfileHeader onClose={closeProfile} />,
      content: (
        <ChatPersonProfile
          spaceId={props.spaceId}
          userId={props.profileUserId}
          fallbackName={props.profileFallbackName}
          currentUserId={props.currentUserId}
          onClose={closeProfile}
        />
      ),
      onClose: closeProfile,
    };
  }
  if (props.pinnedOpen)
    return {
      id: "pinned",
      label: "Resize the pinned messages",
      width: 360,
      narrow: "cover",
      header: <ChatPinnedHeader spaceId={props.spaceId} conversationId={props.conversationId} />,
      content: <ChatPinnedList spaceId={props.spaceId} conversationId={props.conversationId} />,
      onClose: props.closePinned ?? useChatSidePanel.getState().closePinned,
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
      participants={conversation && props.restricted ? conversation.participants : undefined}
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
