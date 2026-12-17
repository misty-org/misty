import { EmptyState, PrivateHandoff } from "@misty/ui";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { spaceChatPath } from "./chat_route";
import { useSpaceChatDraft } from "./composer/use_space_chat_draft";
import { useSpaceChatAccess } from "./hooks/use_space_chat_access";
import { useMentionRunAsks } from "./MentionRunAsks";
import {
  currentOwner,
  editRequest,
  runPrivateRequest,
  stopPrivateRequest,
  usePrivateRequests,
  type PrivateRequest,
} from "./mention_runs";
import { useSpaceConversationList } from "./space_conversations_resource";

export function WorkbenchHandoff({ id, spaceId }: { id: string; spaceId: string }) {
  const item = usePrivateRequests((state) => state.entries[id]);
  if (!item || item.spaceId !== spaceId || !currentOwner(item))
    return (
      <EmptyState
        title="This private draft isn’t available in this window"
        line="Open a request from the original chat."
      />
    );
  return <Request key={item.id} item={item} />;
}

function Request({ item }: { item: PrivateRequest }) {
  const { spaceId, conversationId, threadId } = item;
  const draft = useSpaceChatDraft(spaceId, threadId ? `thread:${threadId}` : conversationId);
  const asks = useMentionRunAsks(item.runId ? [item.runId] : []);
  const conversations = useSpaceConversationList(spaceId);
  const channel = conversations.data?.find(
    (c) =>
      c.id === conversationId &&
      c.space_id === spaceId &&
      c.readable !== false &&
      !c.archived_at &&
      !c.left_at &&
      c.project_member !== false &&
      c.kind === "text",
  );
  const access = useSpaceChatAccess(spaceId, channel);
  const allowed = access.canWriteMessages && (!conversationId || !!channel);
  const conflict = !!draft.text.trim() && draft.text !== item.text && draft.text !== item.result;
  const warning = !allowed
    ? "This chat is unavailable or read-only."
    : conflict
      ? "A newer draft is in chat. Finish or clear it before using this reply."
      : undefined;
  const back = () => {
    if (!currentOwner(item)) return;
    const params = new URLSearchParams({ team: "1" });
    if (conversationId) params.set("conversation", conversationId);
    if (threadId) params.set("thread", threadId);
    requestOpenRoute(spaceChatPath(spaceId, params));
  };
  return (
    <PrivateHandoff
      agent={item.agent.agent_name}
      destination={item.channelName}
      prompt={item.prompt}
      result={item.result}
      status={item.status}
      progress={asks.phrase}
      approvals={asks.cards}
      error={item.error}
      warning={warning}
      onBack={back}
      onStop={item.runId ? () => void stopPrivateRequest(item) : undefined}
      onRun={() => void runPrivateRequest(item.id)}
      onChange={(field, text) => editRequest(item, field, text)}
      onReturn={() => {
        if (
          warning ||
          !currentOwner(item) ||
          item.status !== "review" ||
          !item.result.trim() ||
          item.result.length > 3000
        )
          return;
        draft.setText(item.result);
        back();
      }}
    />
  );
}
