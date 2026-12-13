import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowUp, Pencil, Square, X } from "lucide-react";
import {
  Avatar,
  AvatarFallback,
  AvatarImage,
  Button,
  ComposerDock,
  ComposerStatusRow,
  EmptyState,
  ErrorState,
  IconButton,
  MessageComposer,
  PaneLoading,
  RenameItemDialog,
  Surface,
  Text,
  composerDockClass,
  composerScrollClass,
  notify,
} from "@misty/ui";
import { useAccountAvatarUrl, useRemoteDevicesStore } from "@/features/account";
import { AgentAvatar } from "@/features/agents";
import type { AgentProfile } from "@/shared/schemas";
import { errorText } from "@/shared/lib/format";
import { personInitials } from "@/shared/lib/person_initials";
import { personTone } from "@/shared/lib/person_tone";
import { AgentTurnContent } from "./AgentTurnCard";
import {
  editMobileQueuedMessage,
  loadMobileThread,
  loadOlderMobileMessages,
  sendMobileThreadMessage,
  stopMobileTurn,
  useMobileAgentThreadsStore,
  withdrawMobileQueuedMessage,
  type MobileLiveTurn,
  type MobileOpenedMessage,
  type MobileOpenedQueueEntry,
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

function QueuedFace({ userId, name, version }: { userId: string; name: string; version?: number }) {
  const picture = useAccountAvatarUrl(userId, version ?? 0);
  return (
    <Avatar size="glyph" tone={personTone(userId || name)}>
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
  const devices = useRemoteDevicesStore((state) => state.devices);
  const [draft, setDraft] = useState("");
  const [sending, setSending] = useState(false);
  const [loadingOlder, setLoadingOlder] = useState(false);
  const [editingQueue, setEditingQueue] = useState<MobileOpenedQueueEntry | null>(null);
  const inputRef = useRef<HTMLTextAreaElement | null>(null);

  useEffect(() => {
    void loadMobileThread(spaceId, channelId, thread.id);
  }, [spaceId, channelId, thread.id]);

  const liveTurns = useMemo(() => Object.values(entry?.live ?? {}), [entry?.live]);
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

  const send = async () => {
    const text = draft.trim();
    if (!text || sending || !canSend) return;
    setSending(true);
    try {
      await sendMobileThreadMessage(spaceId, channelId, thread.id, text);
      setDraft("");
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setSending(false);
    }
  };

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

  const queueRows = entry.queue.length ? (
    <div role="list" aria-label="Queued messages" className="contents">
      {entry.queue.map((item) => {
        const sender = item.row.sender_user_id;
        const mine = sender === me;
        const senderName = nameOf(sender);
        const targetId = item.row.target_device_id ?? "";
        const targetDevice = targetId ? devices.find((d) => d.id === targetId) : undefined;
        const label =
          targetId && targetDevice && !targetDevice.online
            ? `Waits for ${targetDevice.name || "computer"} to wake`
            : mine
              ? "Queued"
              : `Queued by ${senderName}`;
        return (
          <div key={item.row.id} role="listitem" className="contents">
            <ComposerStatusRow
              face={<QueuedFace userId={sender} name={senderName} version={versionOf(sender)} />}
              label={label}
              actions={
                mine ? (
                  <>
                    <IconButton label="Edit queued message" onClick={() => setEditingQueue(item)}>
                      <Pencil />
                    </IconButton>
                    <IconButton
                      label="Withdraw queued message"
                      onClick={() =>
                        void withdrawMobileQueuedMessage(
                          spaceId,
                          channelId,
                          thread.id,
                          item.row.id,
                        ).catch((reason: unknown) =>
                          notify({ message: errorText(reason), tone: "error" }),
                        )
                      }
                    >
                      <X />
                    </IconButton>
                  </>
                ) : undefined
              }
            >
              {item.text}
            </ComposerStatusRow>
          </div>
        );
      })}
    </div>
  ) : undefined;

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      <div
        className={`flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-3 py-3 ${composerScrollClass}`}
      >
        {entry.hasOlder ? (
          <div className="flex justify-center">
            <Button
              variant="quiet"
              size="sm"
              disabled={loadingOlder}
              onClick={() => {
                setLoadingOlder(true);
                void loadOlderMobileMessages(spaceId, channelId, thread.id)
                  .catch((reason: unknown) =>
                    notify({ message: errorText(reason), tone: "error" }),
                  )
                  .finally(() => setLoadingOlder(false));
              }}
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
          <MessageItem
            key={message.row.id}
            message={message}
            agent={agent}
            nameOf={nameOf}
            versionOf={versionOf}
            threadId={thread.id}
            canAnswer={canAnswer}
          />
        ))}

        {liveTurns.map((turn) => (
          <LiveTurnItem
            key={turn.nonce}
            turn={turn}
            agent={agent}
            threadId={thread.id}
            canAnswer={canAnswer}
            onForceStop={() => stop(true)}
          />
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
            inputProps={{
              value: draft,
              disabled: sending,
              placeholder: isRunning ? "Queue a message…" : `Message ${agent.name}…`,
              "aria-label": `Message ${agent.name}`,
              onChange: (event) => setDraft(event.target.value),
              onKeyDown: (event) => {
                if (event.key === "Enter" && !event.shiftKey) {
                  event.preventDefault();
                  void send();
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
                  disabled={sending || !draft.trim()}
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

      {editingQueue ? (
        <RenameItemDialog
          key={editingQueue.row.id}
          title="Edit queued message"
          initialName={editingQueue.text}
          onConfirm={(next) =>
            editMobileQueuedMessage(spaceId, channelId, thread.id, editingQueue.row.id, next)
          }
          onClose={() => setEditingQueue(null)}
        />
      ) : null}
    </div>
  );
}
