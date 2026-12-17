import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowUp, Square } from "lucide-react";
import {
  Avatar,
  AvatarFallback,
  AvatarImage,
  Button,
  ComposerDock,
  EmptyState,
  ErrorState,
  IconButton,
  MessageComposer,
  PaneLoading,
  Surface,
  Text,
  composerDockClass,
  composerScrollClass,
  notify,
} from "@misty/ui";
import { useAccountAvatarUrl } from "@/features/account";
import { AgentAvatar, ThreadQueue } from "@/features/agents";
import type { AgentProfile } from "@/shared/schemas";
import { useChatScroll } from "@/shared/hooks/use_chat_scroll";
import { errorText } from "@/shared/lib/format";
import { personInitials } from "@/shared/lib/person_initials";
import { personTone } from "@/shared/lib/person_tone";
import { AgentTurnContent } from "./AgentTurnCard";
import { useMobileThreadDraft } from "./use_mobile_thread_draft";
import {
  editMobileQueuedMessage,
  loadMobileThread,
  loadOlderMobileMessages,
  stopMobileTurn,
  useMobileAgentThreadsStore,
  withdrawMobileQueuedMessage,
  type MobileLiveTurn,
  type MobileOpenedMessage,
  type MobileThreadRow,
  type MobileTurnItem,
} from "./mobile_agent_threads";

function unavailableCopy(reason: "removed" | "private"): string {
  if (reason === "private") return "This channel's agent is private now, so it can't run here";
  return "This channel's agent was removed, so it can't run here";
}

function PersonFace({ userId, name, version }: { userId: string; name: string; version?: number }) {
  const picture = useAccountAvatarUrl(userId, version ?? 0);
  return (
    <Avatar size="xs" tone={personTone(userId || name)}>
      {picture ? <AvatarImage src={picture} alt="" /> : null}
      <AvatarFallback>{personInitials(name)}</AvatarFallback>
    </Avatar>
  );
}

function MessageItem({
  message,
  agent,
  nameOf,
  versionOf,
  threadId,
  canAnswer,
}: {
  message: MobileOpenedMessage;
  agent: AgentProfile;
  nameOf: (userId: string) => string;
  versionOf: (userId: string) => number | undefined;
  threadId: string;
  canAnswer: boolean;
}) {
  if (message.row.kind === "person") {
    const senderName = nameOf(message.row.sender_user_id);
    return (
      <Surface tone="card" radius="xl" className="flex flex-col gap-1.5 p-3">
        <div className="flex items-center gap-2">
          <PersonFace
            userId={message.row.sender_user_id}
            name={senderName}
            version={versionOf(message.row.sender_user_id)}
          />
          <Text size="control" weight="medium" tone="bright">
            {senderName}
          </Text>
        </div>
        <Text wrap size="body" className="whitespace-pre-wrap">
          {message.text ?? ""}
        </Text>
      </Surface>
    );
  }

  if (message.row.kind === "report") {
    return (
      <div className="flex flex-col gap-1.5 px-1 py-1">
        <div className="flex items-center gap-2">
          <AgentAvatar agent={agent} face size="xs" />
          <Text size="control" weight="medium" tone="bright">
            {agent.name}
          </Text>
        </div>
        <Text wrap size="body" className="whitespace-pre-wrap">
          {message.text ?? ""}
        </Text>
      </div>
    );
  }

  if (message.row.kind === "agent" && message.turn) {
    return (
      <div className="flex flex-col gap-1.5 px-1 py-1">
        <div className="flex items-center gap-2">
          <AgentAvatar agent={agent} face size="xs" />
          <Text size="control" weight="medium" tone="bright">
            {agent.name}
          </Text>
        </div>
        <AgentTurnContent
          threadId={threadId}
          items={message.turn.items}
          fallbackText={message.turn.message.content}
          live={!message.turn.done}
          canAnswer={canAnswer}
          stoppedBy={message.row.stopped_by}
        />
      </div>
    );
  }

  return null;
}

function LiveTurnItem({
  turn,
  agent,
  threadId,
  canAnswer,
  onForceStop,
}: {
  turn: MobileLiveTurn;
  agent: AgentProfile;
  threadId: string;
  canAnswer: boolean;
  onForceStop: () => void;
}) {
  const orderedItems = turn.order
    .map((id) => turn.items[id])
    .filter((item): item is MobileTurnItem => Boolean(item));

  return (
    <div className="flex flex-col gap-1.5 px-1 py-1">
      <div className="flex items-center gap-2">
        <AgentAvatar agent={agent} face size="xs" />
        <Text size="control" weight="medium" tone="bright">
          {agent.name}
        </Text>
      </div>
      <AgentTurnContent
        threadId={threadId}
        items={orderedItems}
        fallbackText={turn.text}
        live
        canAnswer={canAnswer}
        stopRequested={turn.stopRequested}
        stopRequestedAt={turn.stopRequestedAt}
        onForceStop={onForceStop}
      />
    </div>
  );
}

export function AgentThreadView({
  spaceId,
  channelId,
  targetDeviceId,
  thread,
  agent,
  me,
  canSend,
  canApprove,
  unavailable,
  nameOf,
  versionOf,
}: {
  spaceId: string;
  channelId: string;
  targetDeviceId?: string;
  thread: MobileThreadRow;
  agent: AgentProfile;
  me: string;
  canSend: boolean;
  canApprove: boolean;
  unavailable?: "removed" | "private";
  nameOf: (userId: string) => string;
  versionOf: (userId: string) => number | undefined;
}) {
  const entry = useMobileAgentThreadsStore((state) => state.threads[thread.id]);
  const { draft, setDraft, sending, invalid, send } = useMobileThreadDraft({
    me,
    spaceId,
    channelId,
    threadId: thread.id,
    targetDeviceId,
    canSend: canSend && !unavailable,
  });
  const [loadingOlder, setLoadingOlder] = useState(false);
  const inputRef = useRef<HTMLTextAreaElement | null>(null);

  useEffect(() => {
    void loadMobileThread(spaceId, channelId, thread.id);
  }, [spaceId, channelId, thread.id]);

  const liveTurns = useMemo(() => Object.values(entry?.live ?? {}), [entry?.live]);
  const loadEarlier = async () => {
    setLoadingOlder(true);
    try {
      await loadOlderMobileMessages(spaceId, channelId, thread.id);
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
      throw reason;
    } finally {
      setLoadingOlder(false);
    }
  };
  const scroll = useChatScroll({
    memoryKey: `mobile:${me}:${spaceId}:${channelId}:${thread.id}`,
    ready: Boolean(entry?.loaded && !(entry.error && !entry.messages.length && !liveTurns.length)),
    size: (entry?.messages.length ?? 0) + liveTurns.length,
    loadOlder: entry?.hasOlder ? loadEarlier : undefined,
    manualPaging: true,
  });
  const isRunning = Boolean(thread.lease_user_id) || liveTurns.length > 0;
  const lastPerson = useMemo(
    () => [...(entry?.messages ?? [])].reverse().find((item) => item.row.kind === "person"),
    [entry?.messages],
  );
  const canStop = Boolean(
    me && isRunning && (thread.lease_user_id === me || lastPerson?.row.sender_user_id === me),
  );
  const canAnswer = Boolean(
    me &&
    (canApprove ||
      thread.lease_user_id === me ||
      lastPerson?.row.sender_user_id === me ||
      liveTurns.some((turn) => turn.userId === me)),
  );

  const stop = (force = false) => {
    const sent = stopMobileTurn(thread.id, force);
    if (!sent) {
      notify({ message: "You're offline, so stop wasn't sent.", tone: "error" });
    }
  };

  if (!entry || (entry.loading && !entry.loaded)) {
    return <PaneLoading label="Loading the thread" />;
  }

  if (entry.error && !entry.messages.length && !liveTurns.length) {
    return (
      <ErrorState
        title="This thread couldn't load"
        line={entry.error}
        action={{
          label: "Try again",
          onClick: () => void loadMobileThread(spaceId, channelId, thread.id),
        }}
      />
    );
  }

  const queueRows = (
    <ThreadQueue
      queue={entry.queue}
      threadId={thread.id}
      me={me}
      nameOf={nameOf}
      versionOf={versionOf}
      onEdit={(item, text) =>
        editMobileQueuedMessage(spaceId, channelId, thread.id, item.row.id, text, item.row.body)
      }
      onWithdraw={(item) => withdrawMobileQueuedMessage(spaceId, channelId, thread.id, item.row.id)}
    />
  );

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      <div
        ref={scroll.scrollRef}
        onScroll={scroll.onScroll}
        className={`flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto [overflow-anchor:none] px-3 py-3 ${composerScrollClass}`}
      >
        {entry.hasOlder ? (
          <div className="flex justify-center">
            <Button
              variant="quiet"
              size="sm"
              disabled={loadingOlder}
              onClick={() => void loadEarlier().catch(() => undefined)}
            >
              Load earlier messages
            </Button>
          </div>
        ) : null}

        {entry.messages.length === 0 && liveTurns.length === 0 ? (
          <EmptyState
            title={agent.name}
            line={agent.description || "Send a message to start this thread."}
          />
        ) : null}

        {entry.messages.map((message) => (
          <div key={message.row.id} data-message-id={message.row.id} className="shrink-0">
            <MessageItem
              message={message}
              agent={agent}
              nameOf={nameOf}
              versionOf={versionOf}
              threadId={thread.id}
              canAnswer={canAnswer}
            />
          </div>
        ))}

        {liveTurns.map((turn) => (
          <div key={turn.nonce} data-message-id={turn.nonce} className="shrink-0">
            <LiveTurnItem
              turn={turn}
              agent={agent}
              threadId={thread.id}
              canAnswer={canAnswer}
              onForceStop={() => stop(true)}
            />
          </div>
        ))}
      </div>

      {unavailable ? (
        <div className={composerDockClass}>
          <Text bare size="meta" tone="muted" wrap className="block py-3 text-center">
            {unavailableCopy(unavailable)}
          </Text>
        </div>
      ) : canSend ? (
        <ComposerDock>
          <MessageComposer
            variant="dock"
            inputRef={inputRef}
            status={queueRows}
            validationMessage={invalid}
            inputProps={{
              value: draft,
              disabled: sending,
              placeholder: isRunning ? "Queue a message…" : `Message ${agent.name}…`,
              "aria-label": `Message ${agent.name}`,
              onChange: (event) => setDraft(event.target.value),
              onKeyDown: (event) => {
                if (
                  event.key === "Enter" &&
                  !event.shiftKey &&
                  !event.nativeEvent.isComposing &&
                  event.nativeEvent.keyCode !== 229
                ) {
                  event.preventDefault();
                  if (!event.repeat) void send();
                }
              },
            }}
            end={
              <div className="flex items-center gap-1">
                {canStop ? (
                  <IconButton label="Stop turn" variant="secondary" onClick={() => stop(false)}>
                    <Square />
                  </IconButton>
                ) : null}
                <IconButton
                  label="Send message"
                  variant="primary"
                  disabled={sending || !draft.trim() || Boolean(invalid)}
                  onClick={() => void send()}
                >
                  <ArrowUp />
                </IconButton>
              </div>
            }
          />
        </ComposerDock>
      ) : (
        <div className={composerDockClass}>
          <Text bare size="meta" tone="muted" wrap className="block py-3 text-center">
            You can read this channel, not send to it
          </Text>
        </div>
      )}
    </div>
  );
}
