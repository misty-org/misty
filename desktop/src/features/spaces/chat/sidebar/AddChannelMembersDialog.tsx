import { useEffect, useMemo, useState } from "react";
import { Users } from "lucide-react";
import {
  Button,
  Checkbox,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  notify,
  SearchField,
  Text,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { loadSpaceMembers } from "@/features/spaces/chat/loadSpaceMembers";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { useSpaceConversations } from "./useSpaceConversations";

export function AddChannelMembersDialog(props: {
  spaceId: string;
  conversation: SpaceConversation;
  open: boolean;
  onOpenChange(open: boolean): void;
}) {
  const { spaceId, conversation, open, onOpenChange } = props;
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  const { upsert, reload } = useSpaceConversations(spaceId);
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<string[]>([]);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    setQuery("");
    setPicked([]);
    if (!members) void loadSpaceMembers(spaceId).catch(() => undefined);
  }, [open, members, spaceId]);

  const joinedIds = useMemo(
    () => new Set(conversation.participants.map((p) => p.user_id).filter(Boolean)),
    [conversation.participants],
  );

  const candidates = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (members ?? []).filter(
      (member) =>
        !joinedIds.has(member.user_id) &&
        (!q || member.name.toLowerCase().includes(q) || member.email.toLowerCase().includes(q)),
    );
  }, [members, joinedIds, query]);

  const toggle = (userId: string) =>
    setPicked((current) =>
      current.includes(userId) ? current.filter((id) => id !== userId) : [...current, userId],
    );

  const submit = async () => {
    if (!picked.length || saving) return;
    setSaving(true);
    try {
      const result = await spacesAPI.addConversationMembers(spaceId, conversation.id, picked);
      upsert(result.conversation);
      void reload().catch(() => undefined);
      onOpenChange(false);
      const count = result.added_user_ids.length;
      notify({
        message:
          count === 1
            ? `Added 1 person to #${conversation.title}.`
            : `Added ${count} people to #${conversation.title}.`,
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not add people to this channel.",
        tone: "error",
      });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="md" layout="scroll">
        <DialogHeader>
          <DialogTitle>{`Add people to #${conversation.title}`}</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-3">
          <SearchField
            wide
            autoFocus
            aria-label="Search Space members"
            placeholder="Find people by name"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onClear={() => setQuery("")}
          />
          {candidates.length === 0 ? (
            <EmptyState
              icon={Users}
              title={query.trim() ? "No matching people" : "Everyone is already in this channel"}
            />
          ) : (
            <div className="grid max-h-64 gap-1 overflow-y-auto">
              {candidates.map((member) => {
                const checked = picked.includes(member.user_id);
                return (
                  <Text
                    as="label"
                    bare
                    size="control"
                    key={member.user_id}
                    className="flex cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 hover:bg-row-hover"
                  >
                    <Checkbox checked={checked} onCheckedChange={() => toggle(member.user_id)} />
                    <span>{member.name}</span>
                  </Text>
                );
              })}
            </div>
          )}
        </DialogBody>
        <DialogFooter>
          <Button
            type="button"
            variant="quiet"
            disabled={saving}
            onClick={() => onOpenChange(false)}
          >
            Cancel
          </Button>
          <Button
            type="button"
            variant="primary"
            disabled={saving || picked.length === 0}
            onClick={() => void submit()}
          >
            Add
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
