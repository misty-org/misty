import { useEffect, useMemo } from "react";
import { useNavigate } from "react-router-dom";
import { ChannelHeader, FramedPage, PaneLoading, ErrorState, EmptyState, useHideTabBar } from "@misty/ui";
import {
  PersonOpenerContext,
  SpaceChat,
  hideChatMembers,
  loadSpaceMembers,
  useChatBar,
  useDirectChat,
  useSpaceConversations,
  useSpacesStore,
  type Space,
  type SpaceConversation,
  type SpaceMember,
} from "@/features/spaces";
import { chatMuteId } from "@/shared/lib/message_notices";
import { openMobilePlace } from "@/mobile/shell/mobile_navigation";
import { AgentChannelScreen } from "@/mobile/screens/agents/AgentChannelScreen";
import { MissingSpace } from "@/mobile/screens/spaces/MissingSpace";

export function ChannelScreen(props: {
  spaceId: string;
  conversationId: string;
  messageId?: string;
  threadId?: string;
}) {
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === props.spaceId));
  const { conversations, loading, error, retry } = useSpaceConversations(props.spaceId);
  const conversation = props.conversationId
    ? conversations.find((item) => item.id === props.conversationId)
    : undefined;
  if (!space)
    return (
      <FramedPage toolbar={<ChannelHeader name="" />}>
        <MissingSpace />
      </FramedPage>
    );
  if (props.conversationId && !conversation && loading)
    return (
      <FramedPage toolbar={<ChannelHeader name="" />}>
        <PaneLoading label="Loading the channel" />
      </FramedPage>
    );
  if (props.conversationId && !conversation)
    return (
      <FramedPage toolbar={<ChannelHeader name="" />}>
        {error ? (
          <ErrorState
            title="Channel couldn’t load"
            line={error}
            action={{ label: "Try again", variant: "secondary", onClick: retry }}
          />
        ) : (
          <EmptyState title="Channel isn’t available" />
        )}
      </FramedPage>
    );
  if (conversation?.kind === "agent")
    return <AgentChannelScreen conversation={conversation} threadId={props.threadId} />;
  return (
    <TextChannelScreen
      space={space}
      conversation={conversation}
      messageId={props.messageId}
      threadId={props.threadId}
    />
  );
}

function useLinkedPlace(messageId?: string, threadId?: string) {
  const navigate = useNavigate();
  useEffect(() => {
    if (!messageId && !threadId) return;
    const params = new URLSearchParams();
    if (messageId) params.set("message", messageId);
    if (threadId) params.set("thread", threadId);
    void navigate({ search: `?${params.toString()}` }, { replace: true });
    return () => {
      void navigate({ search: "" }, { replace: true });
    };
  }, [messageId, threadId, navigate]);
}

function TextChannelScreen(props: {
  space: Space;
  conversation?: SpaceConversation;
  messageId?: string;
  threadId?: string;
}) {
  const { space, conversation } = props;
  useHideTabBar();
  const conversationId = conversation?.id ?? "";
  const members = useSpacesStore((state) => state.membersBySpace[space.id]);
  useEffect(() => {
    if (!members) void loadSpaceMembers(space.id).catch(() => undefined);
  }, [members, space.id]);
  useLinkedPlace(props.messageId, props.threadId);
  const direct = useDirectChat(space.id, conversation);
  const bar = useChatBar({
    spaceId: space.id,
    conversationId,
    muteId: chatMuteId(space.id, conversationId),
  });
  const openPerson = useMemo(
    () => (member: SpaceMember) => {
      hideChatMembers();
      openMobilePlace({ kind: "person", spaceId: space.id, userId: member.user_id }, true);
    },
    [space.id],
  );
  return (
    <PersonOpenerContext.Provider value={openPerson}>
      <SpaceChat
        spaceId={space.id}
        spaceName={space.name}
        conversationId={conversationId}
        dm={direct}
        searchedText={bar.searchedText}
        onCloseSearch={bar.closeSearch}
        actions={bar.actions}
        search={bar.search}
      />
    </PersonOpenerContext.Provider>
  );
}
