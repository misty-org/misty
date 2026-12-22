import { useEffect, useMemo } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { EmptyState, FramedPage, ToolSuspense } from "@misty/ui";
import { agentChannelPagePort } from "@/features/spaces/overview/section_ports";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useChatBar } from "./components/ChatBarButtons";
import {
  AgentChannelClosed,
  ConversationLoadState,
  ConversationUnavailable,
} from "./components/ConversationStates";
import { spaceChatPath } from "./chat_route";
import { useSpaceConversationList } from "./space_conversations_resource";
import { useSpaceThreads } from "./sidebar/use_space_threads";
import { chatMuteId } from "@/shared/lib/message_notices";
import { loadSpaceMembers } from "./load_space_members";
import { SpaceChat } from "./SpaceChat";
import { useDirectChat } from "./components/DirectChat";
import { ChatPanelScope } from "./ChatPanelScope";
import { useScopedChatPanel } from "./chat_side_panel_store";

type EntryProps = React.ComponentProps<typeof SpaceChat> & { assistantChannel?: string };

export function SpaceChatEntry(props: EntryProps) {
  const [params] = useSearchParams();
  const conversationId =
    props.assistantChannel ?? props.conversationId ?? params.get("conversation") ?? "";
  return (
    <ChatPanelScope spaceId={props.spaceId} conversationId={conversationId}>
      <Conversation
        {...props}
        conversationId={conversationId}
        threadId={params.get("thread") ?? undefined}
      />
    </ChatPanelScope>
  );
}

function Conversation({
  assistantChannel,
  threadId,
  ...props
}: EntryProps & { conversationId: string; threadId?: string }) {
  const { spaceId } = props;
  const conversationId = assistantChannel ?? props.conversationId;
  const navigate = useNavigate();
  const [params, setParams] = useSearchParams();
  const listed = useSpaceConversationList(conversationId ? spaceId : "");
  const openConversation = conversationId
    ? listed.data?.find((item) => item.id === conversationId)
    : undefined;
  const agentChannel = openConversation?.kind === "agent" ? openConversation : undefined;
  const members = useSpacesStore((s) => s.membersBySpace[spaceId]);
  const nodesLoaded = useSpacesStore((s) => Boolean(s.nodesBySpace[spaceId]));
  const loadNodes = useSpacesStore((s) => s.loadNodes);
  useEffect(() => {
    if (!members) void loadSpaceMembers(spaceId).catch(() => {});
  }, [members, spaceId]);
  useEffect(() => {
    if (!nodesLoaded) void loadNodes(spaceId).catch(() => {});
  }, [nodesLoaded, loadNodes, spaceId]);
  const direct = useDirectChat(spaceId, openConversation);
  const spaceThreads = useSpaceThreads(spaceId);
  const channelThreads = useMemo(
    () =>
      spaceThreads
        .filter((thread) => (thread.root.conversation_id ?? "") === conversationId)
        .sort((a, b) => b.last_reply_at.localeCompare(a.last_reply_at)),
    [spaceThreads, conversationId],
  );
  const threadPanel = useScopedChatPanel((state) => state);
  const threadUnread = channelThreads.reduce((sum, thread) => sum + thread.unread_count, 0);
  const latestThread = channelThreads[0];
  const bar = useChatBar({
    spaceId,
    conversationId,
    muteId: chatMuteId(spaceId, conversationId),
    threads:
      !direct && !agentChannel && (channelThreads.length > 0 || Boolean(threadPanel.threadRootId))
        ? {
            unread: threadUnread,
            open: Boolean(threadPanel.threadRootId),
            toggle: () => {
              if (threadPanel.threadRootId) {
                threadPanel.closeThread();
                if (params.has("thread")) {
                  const next = new URLSearchParams(params);
                  next.delete("thread");
                  setParams(next, { replace: true });
                }
              } else if (latestThread) {
                threadPanel.openThread(latestThread.root.id, latestThread.root);
              }
            },
          }
        : undefined,
  });
  const AgentChannelPage = agentChannelPagePort.maybe();
  const backToChat = () => navigate(spaceChatPath(spaceId), { replace: true });
  if (conversationId && !listed.data)
    return (
      <ConversationLoadState
        error={listed.error ? "Check your connection and try again." : ""}
        onRetry={() => void listed.reload()}
      />
    );
  if (
    conversationId &&
    (!openConversation ||
      openConversation.archived_at ||
      openConversation.space_id !== spaceId ||
      (!agentChannel && openConversation.readable === false))
  )
    return <ConversationUnavailable onBack={backToChat} />;
  const inWork = params.get("work") === "1" || params.has("thread");
  if (
    AgentChannelPage &&
    agentChannel?.readable &&
    (agentChannel.agent_id || agentChannel.agent_unavailable)
  ) {
    if (!inWork) {
      const workParams = new URLSearchParams({ conversation: agentChannel.id, work: "1" });
      if (threadId) workParams.set("thread", threadId);
      return (
        <FramedPage>
          <EmptyState
            title="Agent channels open in Work"
            line="Chats is for conversations. Open this agent session in Work to run tools and view threads."
            action={{
              label: "Open in Work",
              onClick: () => navigate(spaceChatPath(spaceId, workParams), { replace: true }),
            }}
          />
        </FramedPage>
      );
    }
    return (
      <ToolSuspense label="Loading the agent channel" what="the agent channel">
        <AgentChannelPage spaceId={spaceId} channel={agentChannel} threadId={threadId} />
      </ToolSuspense>
    );
  }
  if (agentChannel)
    return (
      <FramedPage>
        {agentChannel.readable ? (
          <ConversationUnavailable onBack={backToChat} />
        ) : (
          <AgentChannelClosed projectName={agentChannel.project_name} onBack={backToChat} />
        )}
      </FramedPage>
    );
  return <SpaceChat {...props} dm={direct} actions={bar.actions} search={bar.search} />;
}
