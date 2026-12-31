import { useId, useMemo, useState, useSyncExternalStore, type KeyboardEvent } from "react";
import { Check, GripVertical, Pencil, Send, Undo2, X } from "lucide-react";
import {
  Badge,
  Button,
  ComposerStatusRow,
  IconButton,
  Input,
  Tooltip,
  notify,
  reorderIds,
  usePointerReorder,
} from "@misty-ui/desktop";
import { QueueOrderMenu } from "./QueueOrderMenu";
import { QueuedSettingsWarningDialog } from "./QueuedSettingsWarningDialog";
import type { OpenedQueueEntry } from "./queuedDeadline";
import { formatSettingsBadge } from "./queuedPromptSettings";
import { getSessionQueueActions, subscribeSessionQueueActions } from "./runPrompt";
import {
  useWorkspaceStructuredSessionStore,
  type PersonalQueuedPrompt,
  type QueuedDeliveryState,
} from "./workspaceStructuredSessionStore";

/** What the list shows of a waiting message, whether it waits in this window or on the server. */
export type QueuedPrompt = Pick<
  PersonalQueuedPrompt,
  "id" | "text" | "ownerUserId" | "createdAt" | "deliveryState" | "settings" | "statusNote"
> & {
  files?: readonly { name: string; mimeType?: string; dataUrl?: string }[];
};

const oneLine = (text: string) => text.replace(/\s+/g, " ").trim();

function isMacPlatform(): boolean {
  return typeof navigator !== "undefined" && navigator.platform.includes("Mac");
}

function isModEnter(event: KeyboardEvent): boolean {
  if (event.key !== "Enter" || event.shiftKey || event.altKey || event.nativeEvent.isComposing) {
    return false;
  }
  return isMacPlatform() ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
}

function toQueueEntry(item: QueuedPrompt, conversationId: string): OpenedQueueEntry {
  return {
    text: item.text,
    failed: false,
    row: {
      id: item.id,
      thread_id: conversationId,
      sender_user_id: item.ownerUserId,
      body: "",
      created_at: new Date(item.createdAt).toISOString(),
    } as OpenedQueueEntry["row"],
  };
}

function deliveryLabel(state: QueuedDeliveryState, isNextUp: boolean): string {
  switch (state) {
    case "steering":
      return "Steering";
    case "sending":
      return "Sending";
    case "after_turn":
      return "After turn";
    case "next":
      return "Next";
    default:
      return isNextUp ? "Next" : "Queued";
  }
}

/**
 * The owner's messages that wait above the composer while an agent or a Bot works: each can be
 * steered into the work (including with attached files), reordered by pointer drag or menu, edited
 * in place, or taken back. Also mounts the settings-change warning dialog for this conversation.
 */
export function WorkspacePromptQueue({
  conversationId,
  queue,
  canSteer,
  steersFiles = true,
  onReorder,
  onEdit,
  onCancel,
  onSteer,
  onCancelSteer,
  onSendQueued,
}: {
  conversationId: string;
  queue: readonly QueuedPrompt[];
  canSteer: boolean;
  /** Whether work under way can take files too. Enabled by default for both agents and Bots. */
  steersFiles?: boolean;
  onReorder?(itemId: string, targetIndex: number): void;
  onEdit?(itemId: string, text: string): void;
  onCancel(itemId: string): void;
  onSteer(text: string, itemId: string): Promise<boolean>;
  onCancelSteer?(itemId: string): void;
  onSendQueued?(itemId: string): Promise<boolean>;
}) {
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingText, setEditingText] = useState("");
  const [localSteeringId, setLocalSteeringId] = useState<string | null>(null);
  const [localSendingId, setLocalSendingId] = useState<string | null>(null);
  const reorderScope = useId();

  const pendingWarning = useWorkspaceStructuredSessionStore(
    (s) => s.sessions[conversationId]?.pendingSettingsWarning ?? null,
  );
  const activeTurnSettings = useWorkspaceStructuredSessionStore(
    (s) => s.sessions[conversationId]?.activeTurnSettings ?? null,
  );
  const sessionActions = useSyncExternalStore(
    subscribeSessionQueueActions,
    () => getSessionQueueActions(conversationId),
    () => getSessionQueueActions(conversationId),
  );

  const adapted = useMemo(
    () => queue.map((item) => toQueueEntry(item, conversationId)),
    [conversationId, queue],
  );

  const canDrag = Boolean(onReorder) && queue.length > 1;
  const steerShortcut = isMacPlatform() ? "⌘↵" : "Ctrl+↵";

  const reorder = usePointerReorder({
    scope: reorderScope,
    axis: "y",
    getDrag: (id) => {
      if (!canDrag || editingId === id) return null;
      const entry = queue.find((item) => item.id === id);
      if (!entry) return null;
      const state = localSteeringId === entry.id ? "steering" : (entry.deliveryState ?? "queued");
      if (state === "steering" || state === "sending") return null;
      return { id, label: oneLine(entry.text) };
    },
    onDrop: (drag, targetId, after) => {
      if (!onReorder) return;
      const ids = queue.map((item) => item.id);
      const nextIds = reorderIds(ids, [drag.id], targetId, after);
      const targetIndex = nextIds.indexOf(drag.id);
      const currentIndex = ids.indexOf(drag.id);
      if (targetIndex >= 0 && targetIndex !== currentIndex) {
        onReorder(drag.id, targetIndex);
      }
    },
    onKeyboardMove: (id, direction) => {
      if (!onReorder) return;
      const currentIndex = queue.findIndex((item) => item.id === id);
      if (currentIndex < 0) return;
      const nextIndex = Math.max(0, Math.min(queue.length - 1, currentIndex + direction));
      if (nextIndex !== currentIndex) onReorder(id, nextIndex);
    },
  });

  const firstWaitingId = useMemo(() => {
    const first = queue.find((item) => {
      const state = localSteeringId === item.id ? "steering" : (item.deliveryState ?? "queued");
      return state !== "steering" && state !== "sending";
    });
    return first?.id;
  }, [localSteeringId, queue]);

  if (!queue.length && !pendingWarning) return null;

  async function handleSteer(item: QueuedPrompt) {
    setLocalSteeringId(item.id);
    try {
      const ok = await onSteer(item.text, item.id);
      // Structured sessions already report specific errors and after-turn notes; custom callers
      // (such as BotChat) rely on this fallback notice when onSteer returns false.
      if (!ok && !sessionActions) {
        notify({ message: "Run couldn’t be steered right now; prompt stays queued." });
      }
    } finally {
      setLocalSteeringId((current) => (current === item.id ? null : current));
    }
  }

  function handleCancelSteer(itemId: string) {
    if (onCancelSteer) onCancelSteer(itemId);
    else sessionActions?.cancelSteer(itemId);
    setLocalSteeringId((current) => (current === itemId ? null : current));
  }

  async function handleSendNow(item: QueuedPrompt) {
    const sendNow = onSendQueued ?? sessionActions?.sendQueuedItem;
    if (!sendNow) return;
    setLocalSendingId(item.id);
    try {
      await sendNow(item.id);
    } finally {
      setLocalSendingId((current) => (current === item.id ? null : current));
    }
  }

  const canSendIdle = Boolean(onSendQueued ?? sessionActions?.sendQueuedItem);

  return (
    <>
      <QueuedSettingsWarningDialog warning={pendingWarning} />
      {queue.length ? (
        <div
          {...reorder}
          data-slot="workspace-prompt-queue"
          role="list"
          aria-label="Queued prompts"
          className="flex max-h-40 min-w-0 flex-col gap-0.5 overflow-y-auto overscroll-contain px-4 pb-1"
        >
          {queue.map((item, index) => {
            const isEditing = editingId === item.id;
            const effectiveState: QueuedDeliveryState =
              localSendingId === item.id
                ? "sending"
                : localSteeringId === item.id
                  ? "steering"
                  : (item.deliveryState ?? "queued");
            const isSteering = effectiveState === "steering";
            const isSending = effectiveState === "sending";
            const busy = isSteering || isSending;
            const itemCanSteer = canSteer && (steersFiles || !item.files?.length);
            const rowDragHandle = canDrag && !isEditing && !busy;
            const isNextUp = canSteer && item.id === firstWaitingId;
            const label = deliveryLabel(effectiveState, isNextUp);
            const settingsBadge = !isEditing
              ? formatSettingsBadge(item.settings, activeTurnSettings)
              : null;

            return (
              <div
                key={item.id}
                role="listitem"
                aria-posinset={index + 1}
                aria-setsize={queue.length}
                data-reorder-item={item.id}
                data-reorder-handle={rowDragHandle ? "" : undefined}
                tabIndex={isEditing ? undefined : 0}
                onKeyDown={(event) => {
                  if (isEditing || busy || !isModEnter(event)) return;
                  if (itemCanSteer) {
                    event.preventDefault();
                    event.stopPropagation();
                    void handleSteer(item);
                  } else if (!canSteer && canSendIdle) {
                    event.preventDefault();
                    event.stopPropagation();
                    void handleSendNow(item);
                  }
                }}
                className="shrink-0"
              >
                <ComposerStatusRow
                  icon={canDrag ? GripVertical : undefined}
                  label={label}
                  actions={
                    <span data-reorder-ignore="" className="flex shrink-0 items-center gap-0.5">
                      {isEditing ? (
                        <>
                          <IconButton
                            label="Save queued prompt"
                            onClick={() => {
                              if (editingText.trim()) onEdit?.(item.id, editingText);
                              setEditingId(null);
                            }}
                          >
                            <Check />
                          </IconButton>
                          <IconButton label="Cancel edit" onClick={() => setEditingId(null)}>
                            <X />
                          </IconButton>
                        </>
                      ) : isSteering ? (
                        <>
                          {settingsBadge ? (
                            <Tooltip content={settingsBadge.tooltip}>
                              <Badge variant="secondary">{settingsBadge.badge}</Badge>
                            </Tooltip>
                          ) : null}
                          <Button
                            size="sm"
                            variant="quiet"
                            icon={Undo2}
                            onClick={() => handleCancelSteer(item.id)}
                          >
                            Cancel steer
                          </Button>
                        </>
                      ) : (
                        <>
                          {settingsBadge ? (
                            <Tooltip content={settingsBadge.tooltip}>
                              <Badge variant="secondary">{settingsBadge.badge}</Badge>
                            </Tooltip>
                          ) : null}
                          {effectiveState === "after_turn" && item.statusNote ? (
                            <Tooltip content={item.statusNote}>
                              <Badge variant="secondary" tone="amber">
                                Waits
                              </Badge>
                            </Tooltip>
                          ) : null}
                          {itemCanSteer ? (
                            <Tooltip content="Steer into current turn" shortcut={steerShortcut}>
                              <Button
                                size="sm"
                                variant="quiet"
                                icon={Send}
                                disabled={busy}
                                onClick={() => void handleSteer(item)}
                              >
                                Steer
                              </Button>
                            </Tooltip>
                          ) : !canSteer && canSendIdle ? (
                            <Tooltip content="Send queued message" shortcut={steerShortcut}>
                              <Button
                                size="sm"
                                variant="quiet"
                                icon={Send}
                                disabled={busy}
                                onClick={() => void handleSendNow(item)}
                              >
                                Send
                              </Button>
                            </Tooltip>
                          ) : null}
                          {onReorder ? (
                            <QueueOrderMenu
                              entries={adapted}
                              index={index}
                              disabled={busy}
                              onMove={(destination) => {
                                const targetIndex = queue.findIndex(
                                  (q) => q.id === destination.row.id,
                                );
                                if (targetIndex >= 0) onReorder(item.id, targetIndex);
                              }}
                            />
                          ) : null}
                          {onEdit ? (
                            <IconButton
                              label="Edit queued prompt"
                              disabled={busy}
                              onClick={() => {
                                setEditingId(item.id);
                                setEditingText(item.text);
                              }}
                            >
                              <Pencil />
                            </IconButton>
                          ) : null}
                          <IconButton
                            label="Cancel queued prompt"
                            disabled={busy}
                            onClick={() => onCancel(item.id)}
                          >
                            <X />
                          </IconButton>
                        </>
                      )}
                    </span>
                  }
                >
                  {isEditing ? (
                    <Input
                      autoFocus
                      aria-label="Edit queued prompt text"
                      value={editingText}
                      onChange={(e) => setEditingText(e.target.value)}
                      onKeyDown={(e) => {
                        if (isModEnter(e) && editingText.trim()) {
                          e.preventDefault();
                          e.stopPropagation();
                          const nextText = editingText.trim();
                          onEdit?.(item.id, nextText);
                          setEditingId(null);
                          if (itemCanSteer) {
                            void handleSteer({ ...item, text: nextText });
                          } else if (!canSteer && canSendIdle) {
                            void handleSendNow({ ...item, text: nextText });
                          }
                        } else if (e.key === "Enter" && editingText.trim()) {
                          e.preventDefault();
                          onEdit?.(item.id, editingText);
                          setEditingId(null);
                        } else if (e.key === "Escape") {
                          e.preventDefault();
                          setEditingId(null);
                        }
                      }}
                    />
                  ) : (
                    item.text +
                    (item.files?.length
                      ? ` (with ${item.files.map(({ name }) => name).join(", ")})`
                      : "")
                  )}
                </ComposerStatusRow>
              </div>
            );
          })}
        </div>
      ) : null}
    </>
  );
}
