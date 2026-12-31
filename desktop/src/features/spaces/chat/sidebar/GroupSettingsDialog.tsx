import { useRef, useState } from "react";
import { Camera, Plus, Trash2, UserMinus } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  Field,
  FileInput,
  IconButton,
  Input,
  SearchablePicker,
  Text,
  notify,
} from "@misty-ui/desktop";
import { useAuth } from "@/features/account";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { spaceCan } from "@/features/spaces/roles/useSpaceRoles";
import { ChatAvatar } from "@/features/spaces/chat/components/ChatAvatar";
import { reloadSpaceConversations } from "@/features/spaces/chat/spaceConversationsResource";
import { useVersionedPicture } from "@/shared/lib/versionedPicture";

export function useGroupPicture(spaceId: string, conversationId: string, version = 0) {
  return useVersionedPicture(`group-avatar:${spaceId}:${conversationId}`, version, (asked) =>
    spacesAPI.conversationAvatar(spaceId, conversationId, asked),
  );
}

export function GroupSettingsDialog({
  spaceId,
  conversation,
  open,
  onOpenChange,
  onUpdated,
}: {
  spaceId: string;
  conversation: SpaceConversation;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onUpdated: (conversation: SpaceConversation) => void;
}) {
  const { user } = useAuth();
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]) ?? [];
  const [title, setTitle] = useState(conversation.title);
  const [busy, setBusy] = useState(false);
  const fileRef = useRef<HTMLInputElement>(null);
  const groupPicture = useGroupPicture(spaceId, conversation.id, conversation.avatar_version ?? 0);

  const canRemoveOthers =
    Boolean(user?.id && conversation.created_by_user_id === user.id) ||
    space?.role === "owner" ||
    spaceCan(space, "administrator");

  const inGroup = new Set(conversation.participants.map((p) => p.user_id).filter(Boolean));
  const addable = members.filter((m) => !inGroup.has(m.user_id));

  const saveTitle = async () => {
    const trimmed = title.trim();
    const prev = conversation.title;
    if (!trimmed || trimmed === prev) return;
    try {
      const updated = await spacesAPI.updateConversation(spaceId, conversation.id, trimmed);
      onUpdated(updated);
      notify({
        message: "Group renamed.",
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .updateConversation(spaceId, conversation.id, prev)
              .then(onUpdated)
              .catch(() => undefined);
          },
        },
      });
    } catch (error) {
      setTitle(prev);
      notify({
        message: error instanceof Error ? error.message : "Could not rename group.",
        tone: "error",
      });
    }
  };

  const uploadPicture = async (file: File | undefined) => {
    if (!file || busy) return;
    setBusy(true);
    try {
      const png = await fileToSquarePng(file);
      const { avatar_version } = await spacesAPI.uploadConversationAvatar(
        spaceId,
        conversation.id,
        png,
      );
      onUpdated({ ...conversation, avatar_version });
      void reloadSpaceConversations(spaceId).catch(() => undefined);
      notify({ message: "Group picture updated." });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not update group picture.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  const addMember = async (targetUserId: string) => {
    if (busy) return;
    setBusy(true);
    try {
      const res = await spacesAPI.addConversationMembers(spaceId, conversation.id, [targetUserId]);
      onUpdated(res.conversation);
      notify({ message: "Added to group." });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not add person to group.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  const removeMember = async (targetUserId: string, label: string) => {
    if (busy) return;
    setBusy(true);
    try {
      const res = await spacesAPI.removeConversationMember(spaceId, conversation.id, targetUserId);
      onUpdated(res.conversation);
      notify({
        message: `Removed ${label} from the group.`,
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .addConversationMembers(spaceId, conversation.id, [targetUserId])
              .then((restored) => onUpdated(restored.conversation))
              .catch(() => undefined);
          },
        },
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not remove person from group.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Group settings</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <div className="flex items-center gap-3">
            <ChatAvatar
              id={conversation.id}
              name={conversation.title}
              src={groupPicture ?? undefined}
              size="lg"
            />
            <div className="flex items-center gap-1.5">
              <FileInput
                ref={fileRef}
                accept="image/*"
                onChange={(event) => {
                  const file = event.target.files?.[0];
                  event.target.value = "";
                  void uploadPicture(file);
                }}
              />
              <Button
                type="button"
                variant="secondary"
                size="sm"
                icon={Camera}
                disabled={busy}
                onClick={() => fileRef.current?.click()}
              >
                Group picture
              </Button>
              {conversation.avatar_version ? (
                <Button
                  type="button"
                  variant="quiet"
                  size="sm"
                  icon={Trash2}
                  disabled={busy}
                  onClick={() =>
                    void spacesAPI
                      .removeConversationAvatar(spaceId, conversation.id)
                      .then(() => {
                        onUpdated({ ...conversation, avatar_version: 0 });
                        notify({ message: "Group picture removed." });
                      })
                      .catch(() => notify({ message: "Could not remove picture.", tone: "error" }))
                  }
                >
                  Remove
                </Button>
              ) : null}
            </div>
          </div>

          <Field label="Group name">
            <Input
              value={title}
              maxLength={80}
              onChange={(event) => setTitle(event.target.value)}
              onBlur={() => void saveTitle()}
            />
          </Field>

          <div className="flex flex-col gap-2">
            <div className="flex items-center justify-between gap-2">
              <Text size="meta" weight="semibold" tone="bright">
                {`People (${conversation.participants.length})`}
              </Text>
              {addable.length > 0 ? (
                <SearchablePicker
                  label="Add people"
                  icon={Plus}
                  variant="secondary"
                  placeholder="Add people"
                  options={addable.map((m) => ({ value: m.user_id, label: m.name }))}
                  value={null}
                  searchLabel="Search Space members"
                  emptyLabel="No one else to add"
                  onPick={(id) => void addMember(id)}
                />
              ) : null}
            </div>
            <div className="misty-scrollbar flex max-h-52 flex-col gap-1 overflow-y-auto">
              {conversation.participants.map((person) => {
                const pid = person.user_id ?? "";
                const isSelf = Boolean(user?.id && pid === user.id);
                return (
                  <div
                    key={pid || person.name}
                    className="flex items-center justify-between gap-2 rounded-sm px-1.5 py-1"
                  >
                    <div className="flex min-w-0 items-center gap-2">
                      <ChatAvatar id={pid || person.name} name={person.name} size="xs" />
                      <Text size="control" tone="default" className="min-w-0 flex-1">
                        {person.name}
                      </Text>
                    </div>
                    {canRemoveOthers && pid && !isSelf ? (
                      <IconButton
                        label={`Remove ${person.name} from group`}
                        disabled={busy}
                        onClick={() => void removeMember(pid, person.name)}
                      >
                        <UserMinus />
                      </IconButton>
                    ) : null}
                  </div>
                );
              })}
            </div>
          </div>
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}

async function fileToSquarePng(file: File): Promise<Blob> {
  const url = URL.createObjectURL(file);
  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const el = new Image();
      el.onload = () => resolve(el);
      el.onerror = () => reject(new Error("Could not read image."));
      el.src = url;
    });
    const side = Math.min(256, Math.max(64, Math.min(img.naturalWidth, img.naturalHeight)));
    const canvas = document.createElement("canvas");
    canvas.width = side;
    canvas.height = side;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("Canvas unavailable.");
    const minDim = Math.min(img.naturalWidth, img.naturalHeight);
    ctx.drawImage(
      img,
      (img.naturalWidth - minDim) / 2,
      (img.naturalHeight - minDim) / 2,
      minDim,
      minDim,
      0,
      0,
      side,
      side,
    );
    return await new Promise<Blob>((resolve, reject) => {
      canvas.toBlob(
        (blob) => (blob ? resolve(blob) : reject(new Error("Could not encode PNG."))),
        "image/png",
      );
    });
  } finally {
    URL.revokeObjectURL(url);
  }
}
