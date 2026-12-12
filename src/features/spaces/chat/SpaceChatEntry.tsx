import { useEffect } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { FramedPage, ToolSuspense } from "@misty/ui";
import { agentChannelPagePort } from "@/features/spaces/overview/section_ports";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useChatBar } from "./components/ChatBarButtons";
import { AgentChannelClosed, ConversationUnavailable } from "./components/ConversationStates";
import { spaceChatPath } from "./chat_route";
import { useSpaceConversationList } from "./space_conversations_resource";
import { chatMuteId } from "@/shared/lib/message_notices";
import { loadSpaceMembers } from "./load_space_members";
import { SpaceChat } from "./SpaceChat";
import { useDirectChat } from "./components/DirectChat";

export function SpaceChatEntry(props: React.ComponentProps<typeof SpaceChat>) {
  const { spaceId } = props;
  const [params] = useSearchParams();
  const conversationId = params.get("conversation") ?? "";
  const threadId = params.get("thread") ?? undefined;
  const navigate = useNavigate();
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
  const bar = useChatBar({
    spaceId,
    conversationId,
    muteId: chatMuteId(spaceId, conversationId),
  });
  const AgentChannelPage = agentChannelPagePort.maybe();
  if (
    AgentChannelPage &&
    agentChannel?.readable &&
    (agentChannel.agent_id || agentChannel.agent_unavailable)
  )
    return (
      <ToolSuspense label="Loading the agent channel" what="the agent channel">
        <AgentChannelPage spaceId={spaceId} channel={agentChannel} threadId={threadId} />
      </ToolSuspense>
    );
  if (agentChannel)
    return (
      <FramedPage>
        {agentChannel.readable ? (
          <ConversationUnavailable
            onBack={() => navigate(spaceChatPath(spaceId), { replace: true })}
          />
        ) : (
          <AgentChannelClosed projectName={agentChannel.project_name} />
        )}
      </FramedPage>
    );
  return (
    <SpaceChat
      {...props}
      dm={direct}
      searchedText={bar.searchedText}
      onCloseSearch={bar.closeSearch}
      actions={bar.actions}
      search={bar.search}
    />
  );
}
