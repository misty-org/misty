import { useState } from "react";
import { Button, EmptyState, PrivateHandoff, Text, notify } from "@misty/ui";
import { spaceRequest } from "@/features/spaces/api/api";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { spaceChatPath } from "./chat_route";
import { useSpaceChatDraft } from "./composer/use_space_chat_draft";
import { useSpaceChatAccess } from "./hooks/use_space_chat_access";
import { useMentionRunAsks } from "./MentionRunAsks";
import {
  currentOwner,
  editRequest,
  openBotHandoff,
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
  const isDirect = spaceId === "direct";
  const draft = useSpaceChatDraft(
    isDirect ? "" : spaceId,
    isDirect ? "" : threadId ? `thread:${threadId}` : conversationId,
  );
  const asks = useMentionRunAsks(item.runId ? [item.runId] : []);
  const conversations = useSpaceConversationList(isDirect ? "" : spaceId);
  const channel = isDirect
    ? undefined
    : conversations.data?.find(
        (c) =>
          c.id === conversationId &&
          c.space_id === spaceId &&
          c.readable !== false &&
          !c.archived_at &&
          !c.left_at &&
          c.project_member !== false &&
          c.kind === "text",
      );
  const access = useSpaceChatAccess(isDirect ? "" : spaceId, channel);
  const allowed = isDirect || (access.canWriteMessages && (!conversationId || !!channel));
  const conflict =
    !isDirect && !!draft.text.trim() && draft.text !== item.text && draft.text !== item.result;
  const warning = !allowed
    ? "This chat is unavailable or read-only."
    : conflict
      ? "A newer draft is in chat. Finish or clear it before using this reply."
      : undefined;
  const [postingBadged, setPostingBadged] = useState(false);
  const back = () => {
    if (!currentOwner(item)) return;
    if (isDirect) {
      requestOpenRoute(`/chats/${encodeURIComponent(conversationId)}`);
      return;
    }
    const params = new URLSearchParams();
    if (conversationId) params.set("conversation", conversationId);
    if (threadId) params.set("thread", threadId);
    requestOpenRoute(spaceChatPath(spaceId, params));
  };
  const postBadged = async () => {
    if (
      postingBadged ||
      warning ||
      !currentOwner(item) ||
      item.status !== "review" ||
      !item.result.trim() ||
      item.result.length > 3000
    ) {
      return;
    }
    setPostingBadged(true);
    try {
      const endpoint = conversationId
        ? `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/messages`
        : `/spaces/${encodeURIComponent(spaceId)}/messages`;
      await spaceRequest(endpoint, {
        method: "POST",
        body: JSON.stringify({
          content: [{ type: "text", text: item.result.trim() }],
          sender_agent_id: item.agent.agent_id,
          ...(threadId ? { thread_root_id: threadId } : {}),
          client_nonce: crypto.randomUUID(),
        }),
      });
      const current = usePrivateRequests.getState().entries;
      const next = { ...current };
      delete next[item.id];
      usePrivateRequests.setState({ entries: next });
      notify({ message: `Posted badged reply as ${item.agent.agent_name}.` });
      back();
    } catch (cause) {
      notify({
        tone: "error",
        message: cause instanceof Error ? cause.message : "Could not post badged reply.",
      });
    } finally {
      setPostingBadged(false);
    }
  };
  const isBot = item.agent.kind === "bot";
  const stageLabel =
    item.status === "draft"
      ? "Draft"
      : item.status === "running"
        ? "Private dispatch"
        : "Reviewed reply";
  return (
    <div className="flex h-full min-h-0 flex-1 flex-col overflow-hidden">
      <div
        className="flex flex-wrap items-center justify-between gap-2 border-b border-edge bg-surface-muted/40 px-6 py-2.5 text-xs"
        data-testid="mention-handoff-preview"
      >
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          <Text size="meta" tone="muted">
            Source: <strong className="text-ink">{item.channelName}</strong> ({spaceId})
          </Text>
          <Text size="meta" tone="muted">
            Destination:{" "}
            <strong className="text-ink">
              {item.agent.agent_name} ({isBot ? "Bot" : "Owned agent"} · {item.agent.agent_id})
            </strong>
          </Text>
        </div>
        <Text size="meta" tone="muted">
          Stage: <strong className="text-ink">{stageLabel}</strong>
        </Text>
      </div>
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
        onRun={() => (isBot ? void openBotHandoff(item) : void runPrivateRequest(item.id))}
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
      {!isDirect && !isBot && !warning && item.status === "review" && item.result.trim() && (
        <div className="flex items-center justify-between gap-2 border-t border-edge px-6 py-3">
          <Text size="meta" tone="muted">
            Or post directly under {item.agent.agent_name}’s badged agent identity.
          </Text>
          <Button
            size="sm"
            variant="secondary"
            disabled={postingBadged}
            onClick={() => void postBadged()}
          >
            Post as {item.agent.agent_name}
          </Button>
        </div>
      )}
    </div>
  );
}
