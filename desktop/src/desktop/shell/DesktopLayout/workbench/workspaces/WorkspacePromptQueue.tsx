import { useMemo, useState } from "react";
import { Check, Pencil, Send, X } from "lucide-react";
import { Button, ComposerStatusRow, IconButton, Input, notify } from "@misty/ui";
import { QueueOrderMenu } from "./QueueOrderMenu";
import type { OpenedQueueEntry } from "./queued_deadline";
import type { PersonalQueuedPrompt } from "./workspace_structured_session_store";

/** What the list shows of a waiting message, whether it waits in this window or on the server. */
export type QueuedPrompt = Pick<
  PersonalQueuedPrompt,
  "id" | "text" | "ownerUserId" | "createdAt"
> & {
  files?: readonly { name: string }[];
};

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

/**
 * The owner's messages that wait above the composer while an agent or a Bot works: each can be
 * steered into the work or taken back, and, where the queue is kept in this window, moved and edited.
 */
export function WorkspacePromptQueue({
  conversationId,
  queue,
  canSteer,
  steersFiles = false,
  onReorder,
  onEdit,
  onCancel,
  onSteer,
}: {
  conversationId: string;
  queue: readonly QueuedPrompt[];
  canSteer: boolean;
  /** Whether work under way can take files too. An agent takes words only; a Bot takes both. */
  steersFiles?: boolean;
  onReorder?(itemId: string, targetIndex: number): void;
  onEdit?(itemId: string, text: string): void;
  onCancel(itemId: string): void;
  onSteer(text: string, itemId: string): Promise<boolean>;
}) {
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingText, setEditingText] = useState("");
  const [steeringId, setSteeringId] = useState<string | null>(null);

  const adapted = useMemo(
    () => queue.map((item) => toQueueEntry(item, conversationId)),
    [conversationId, queue],
  );

  if (!queue.length) return null;

  async function handleSteer(item: QueuedPrompt) {
    setSteeringId(item.id);
    try {
      const ok = await onSteer(item.text, item.id);
      if (!ok) {
        notify({ message: "Run couldn’t be steered right now; prompt stays queued." });
      }
    } finally {
      setSteeringId(null);
    }
  }

  return (
    <div
      data-slot="workspace-prompt-queue"
      role="list"
      aria-label="Queued prompts"
      className="flex max-h-40 min-w-0 flex-col gap-0.5 overflow-y-auto overscroll-contain px-4 pb-1"
    >
      {queue.map((item, index) => {
        const isEditing = editingId === item.id;
        const busy = steeringId === item.id;
        return (
          <div
            key={item.id}
            role="listitem"
            aria-posinset={index + 1}
            aria-setsize={queue.length}
            className="shrink-0"
          >
            <ComposerStatusRow
              label="Queued"
              actions={
                isEditing ? (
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
                ) : (
                  <>
                    {canSteer && (steersFiles || !item.files) ? (
                      <Button
                        size="sm"
                        variant="quiet"
                        icon={Send}
                        disabled={busy}
                        onClick={() => void handleSteer(item)}
                      >
                        Steer
                      </Button>
                    ) : null}
                    {onReorder ? (
                      <QueueOrderMenu
                        entries={adapted}
                        index={index}
                        disabled={busy}
                        onMove={(destination) => {
                          const targetIndex = queue.findIndex((q) => q.id === destination.row.id);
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
                )
              }
            >
              {isEditing ? (
                <Input
                  aria-label="Edit queued prompt text"
                  value={editingText}
                  onChange={(e) => setEditingText(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && editingText.trim()) {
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
                (item.files ? ` (with ${item.files.map(({ name }) => name).join(", ")})` : "")
              )}
            </ComposerStatusRow>
          </div>
        );
      })}
    </div>
  );
}
