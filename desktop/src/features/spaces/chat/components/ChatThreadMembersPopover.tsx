import { useMemo, useState } from "react";
import { UserMinus, UserPlus, Users } from "lucide-react";
import {
  Button,
  IconButton,
  Popover,
  PopoverContent,
  PopoverTrigger,
  SearchField,
  Separator,
  Text,
  notify,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceMember, SpaceThread } from "@/features/spaces/api/dto/entities";
import { ChatAvatar } from "./ChatAvatar";

export function ChatThreadMembersPopover({
  spaceId,
  threadId,
  thread,
  members,
  currentUserId,
  canManage,
  onThreadUpdated,
}: {
  spaceId: string;
  threadId: string;
  thread: SpaceThread;
  members: SpaceMember[];
  currentUserId?: string;
  canManage: boolean;
  onThreadUpdated: (next: SpaceThread) => void;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [busyId, setBusyId] = useState("");

  const memberIds = useMemo(() => new Set(thread.member_user_ids ?? []), [thread.member_user_ids]);
  const inThread = useMemo(
    () => members.filter((member) => memberIds.has(member.user_id)),
    [members, memberIds],
  );
  const available = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return members.filter(
      (member) =>
        !memberIds.has(member.user_id) &&
        (!needle || (member.username || member.name).toLowerCase().includes(needle)),
    );
  }, [members, memberIds, query]);

  const canRemoveOthers =
    canManage || Boolean(currentUserId && thread.root.sender_user_id === currentUserId);

  const refresh = async () => {
    const res = await spacesAPI.getThread(spaceId, threadId);
    onThreadUpdated(res.thread);
  };

  const addMember = async (member: SpaceMember) => {
    if (busyId) return;
    setBusyId(member.user_id);
    try {
      await spacesAPI.addThreadMembers(spaceId, threadId, [member.user_id]);
      await refresh();
      notify({ message: `Added ${member.username} to this private thread.` });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not add that person.",
        tone: "error",
      });
    } finally {
      setBusyId("");
    }
  };

  const removeMember = async (member: SpaceMember) => {
    if (busyId) return;
    setBusyId(member.user_id);
    try {
      await spacesAPI.removeThreadMember(spaceId, threadId, member.user_id);
      await refresh();
      notify({
        message:
          member.user_id === currentUserId
            ? "Left this private thread."
            : `Removed ${member.username} from this private thread.`,
        action:
          member.user_id !== currentUserId
            ? {
                label: "Undo",
                onSelect: () => {
                  void spacesAPI
                    .addThreadMembers(spaceId, threadId, [member.user_id])
                    .then(refresh)
                    .catch(() => undefined);
                },
              }
            : undefined,
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not remove that person.",
        tone: "error",
      });
    } finally {
      setBusyId("");
    }
  };

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <IconButton label="Private thread members" aria-pressed={open}>
          <Users />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent align="end">
        <div className="flex w-72 flex-col gap-2.5 p-1">
          <div className="flex items-center justify-between gap-2">
            <Text size="control" weight="semibold" tone="bright">
              Private thread members
            </Text>
            <Text size="caption" tone="muted">
              {inThread.length}
            </Text>
          </div>
          <div className="flex max-h-40 flex-col gap-1 overflow-y-auto">
            {inThread.map((member) => {
              const allowRemove = canRemoveOthers || member.user_id === currentUserId;
              const label = member.username || member.name;
              return (
                <div
                  key={member.user_id}
                  className="flex items-center justify-between gap-2 rounded-sm px-1.5 py-1"
                >
                  <div className="flex min-w-0 items-center gap-2">
                    <ChatAvatar id={member.user_id} name={label} size="xs" />
                    <Text size="meta" tone="default" className="min-w-0">
                      {label}
                    </Text>
                  </div>
                  {allowRemove ? (
                    <Button
                      type="button"
                      variant="quiet"
                      icon={UserMinus}
                      disabled={busyId === member.user_id}
                      onClick={() => void removeMember(member)}
                    >
                      {member.user_id === currentUserId ? "Leave" : "Remove"}
                    </Button>
                  ) : null}
                </div>
              );
            })}
          </div>
          <Separator />
          <SearchField
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onClear={() => setQuery("")}
            placeholder="Add someone"
            aria-label="Search people to add"
          />
          <div className="flex max-h-36 flex-col gap-1 overflow-y-auto">
            {available.length === 0 ? (
              <Text size="meta" tone="muted" className="px-1.5 py-1">
                {query.trim() ? "No matching people." : "Everyone here is already in this thread."}
              </Text>
            ) : (
              available.slice(0, 20).map((member) => {
                const label = member.username || member.name;
                return (
                  <div
                    key={member.user_id}
                    className="flex items-center justify-between gap-2 rounded-sm px-1.5 py-1 hover:bg-row-hover"
                  >
                    <div className="flex min-w-0 items-center gap-2">
                      <ChatAvatar id={member.user_id} name={label} size="xs" />
                      <Text size="meta" tone="default" className="min-w-0">
                        {label}
                      </Text>
                    </div>
                    <Button
                      type="button"
                      variant="secondary"
                      icon={UserPlus}
                      disabled={busyId === member.user_id}
                      onClick={() => void addMember(member)}
                    >
                      Add
                    </Button>
                  </div>
                );
              })
            )}
          </div>
        </div>
      </PopoverContent>
    </Popover>
  );
}
