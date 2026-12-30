import { useEffect, useMemo, useState } from "react";
import { Bot, GitBranch, MessageSquare } from "lucide-react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DropdownMenu,
  DropdownMenuContent,
  FieldError,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  PaneLoading,
  Surface,
  Text,
  notify,
} from "@misty/ui";
import { requestOpenRoute } from "@/shared/lib/open_route";
import {
  changeChatRole,
  getChatRole,
  undoChatRoleChange,
  type ChatRoleKind,
  type ChatRoleRecord,
} from "./chat_role_change";

export interface ParentThreadChoice {
  id: string;
  title: string;
  folderName?: string;
}

export interface ChatRoleChangeDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  account: string;
  conversationId: string;
  title: string;
  /** Other threads available as parents when converting into a worker. */
  parentCandidates: readonly ParentThreadChoice[];
  /** Syncs parent link in the host's thread list / session registry when role changes or undoes. */
  onApplied?: (record: ChatRoleRecord) => void;
}

const ROLE_OPTIONS: ReadonlyArray<{
  value: ChatRoleKind;
  label: string;
  icon: typeof MessageSquare;
}> = [
  { value: "thread", label: "Thread", icon: MessageSquare },
  { value: "worker", label: "Worker", icon: GitBranch },
  { value: "bot", label: "Bot", icon: Bot },
];

/**
 * Converts a chat between standalone thread, nested worker under a parent thread, and Bot
 * (TEAM-39), with persisted SQLite rollback and an Undo action toast.
 *
 * Converting to a Bot preserves Misty's signed-Bot-card rule by routing to the owner's real Bot
 * setup flow on their confirmed computer while recording the conversion + undo handle.
 */
export function ChatRoleChangeDialog({
  open,
  onOpenChange,
  account,
  conversationId,
  title,
  parentCandidates,
  onApplied,
}: ChatRoleChangeDialogProps) {
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [current, setCurrent] = useState<ChatRoleRecord | null>(null);
  const [targetRole, setTargetRole] = useState<ChatRoleKind>("thread");
  const [parentId, setParentId] = useState<string>("");

  const eligibleParents = useMemo(
    () => parentCandidates.filter((item) => item.id !== conversationId),
    [conversationId, parentCandidates],
  );

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    setLoading(true);
    setError("");
    void getChatRole(account, conversationId)
      .then((record) => {
        if (cancelled) return;
        setCurrent(record);
        setTargetRole(record.role);
        setParentId(record.parentConversationId || eligibleParents[0]?.id || "");
      })
      .catch((cause) => {
        if (cancelled) return;
        setError(cause instanceof Error ? cause.message : String(cause));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [account, conversationId, eligibleParents, open]);

  const selectedParent = useMemo(
    () => eligibleParents.find((item) => item.id === parentId) ?? null,
    [eligibleParents, parentId],
  );

  const unchanged =
    current !== null &&
    current.role === targetRole &&
    (targetRole !== "worker" || current.parentConversationId === parentId);

  const canConfirm =
    !loading && !saving && !unchanged && (targetRole !== "worker" || Boolean(parentId));

  const submit = async () => {
    if (!canConfirm) return;
    setSaving(true);
    setError("");
    try {
      const updated = await changeChatRole({
        account,
        conversationId,
        targetRole,
        parentConversationId: targetRole === "worker" ? parentId : undefined,
        label: title,
      });
      onApplied?.(updated);
      onOpenChange(false);

      const undoToken = updated.undoToken;
      const roleLabel =
        targetRole === "thread"
          ? "standalone thread"
          : targetRole === "worker"
            ? `worker under ${selectedParent?.title ?? "parent thread"}`
            : "Bot";

      notify({
        message: `Converted “${title}” to a ${roleLabel}.`,
        action: undoToken
          ? {
              label: "Undo",
              onSelect: () => {
                void undoChatRoleChange({
                  account,
                  conversationId,
                  undoToken,
                  label: title,
                })
                  .then((restored) => {
                    onApplied?.(restored);
                    notify({ message: `Restored “${title}” back to ${restored.role}.` });
                  })
                  .catch((cause) => {
                    notify({
                      tone: "error",
                      message:
                        cause instanceof Error ? cause.message : "Couldn’t undo role change.",
                    });
                  });
              },
            }
          : undefined,
      });

      if (targetRole === "bot") {
        const params = new URLSearchParams({
          new: "1",
          seed_title: title,
          from_thread: conversationId,
        });
        requestOpenRoute(`/bots?${params.toString()}`);
      }
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Convert chat role</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {loading ? (
            <PaneLoading label="Loading current role" />
          ) : (
            <div className="flex min-w-0 flex-col gap-4">
              <Text as="p" bare size="meta" tone="muted" wrap className="m-0">
                Choose how “{title}” acts in Build and the Office. You can undo right after
                converting.
              </Text>

              <ChoiceGroup<ChatRoleKind>
                label="Target chat role"
                value={targetRole}
                options={ROLE_OPTIONS}
                onChange={setTargetRole}
              />

              {targetRole === "thread" ? (
                <Surface tone="well" radius="md" className="p-3">
                  <Text as="p" bare size="meta" tone="default" wrap className="m-0">
                    Runs as an independent top-level Build thread with its own checkout and no
                    parent worker link.
                  </Text>
                </Surface>
              ) : null}

              {targetRole === "worker" ? (
                <div className="flex min-w-0 flex-col gap-2">
                  <Text as="span" bare size="meta" weight="medium" tone="bright">
                    Parent thread
                  </Text>
                  {eligibleParents.length === 0 ? (
                    <Text as="p" bare size="meta" tone="muted" wrap className="m-0">
                      Create another Build thread first so this chat can attach under it as a
                      worker.
                    </Text>
                  ) : (
                    <DropdownMenu>
                      <MenuTrigger
                        variant="secondary"
                        label="Parent thread"
                        value={selectedParent?.title || "Choose parent thread"}
                      />
                      <DropdownMenuContent align="start">
                        <MenuRadioGroup value={parentId} onValueChange={setParentId}>
                          {eligibleParents.map((item) => (
                            <MenuRadioItem
                              key={item.id}
                              value={item.id}
                              label={
                                item.folderName ? `${item.title} (${item.folderName})` : item.title
                              }
                            />
                          ))}
                        </MenuRadioGroup>
                      </DropdownMenuContent>
                    </DropdownMenu>
                  )}
                </div>
              ) : null}

              {targetRole === "bot" ? (
                <Surface tone="well" radius="md" className="p-3">
                  <Text as="p" bare size="meta" tone="default" wrap className="m-0">
                    Opens Misty’s Bots page pre-filled with this chat so you can sign its Bot card
                    on your confirmed computer and choose its schedules and permissions.
                  </Text>
                </Surface>
              ) : null}

              {error ? <FieldError message={error} /> : null}
            </div>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={saving} onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!canConfirm} onClick={() => void submit()}>
            {targetRole === "bot" ? "Continue to Bots" : "Convert"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
