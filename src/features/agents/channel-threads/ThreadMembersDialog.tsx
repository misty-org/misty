import { useEffect, useState } from "react";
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
  FieldError,
  PaneLoading,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
} from "@misty/ui";
import { useSpacesStore } from "@/features/spaces";
import { threadAPI } from "./thread_api";
import { loadChannel } from "./thread_store";
import type { AgentThreadRow, ThreadPlace } from "./thread_types";

export function ThreadMembersDialog({
  place,
  thread,
  me,
  onClose,
}: {
  place: ThreadPlace;
  thread: AgentThreadRow;
  me: string;
  onClose(): void;
}) {
  const [picked, setPicked] = useState<string[]>(() =>
    thread.members.filter((id) => id !== thread.maker_user_id),
  );
  const [readers, setReaders] = useState<string[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const members = useSpacesStore((state) => state.membersBySpace[place.spaceId]);
  useEffect(() => {
    let live = true;
    void threadAPI
      .projectMembers(place.spaceId, place.projectId)
      .then((answer) => {
        if (live) setReaders(answer.members.map((member) => member.user_id));
      })
      .catch(() => {
        if (live) setReaders([]);
      });
    return () => {
      live = false;
    };
  }, [place.spaceId, place.projectId]);
  const people = (members ?? []).filter(
    (member) =>
      member.user_id !== me &&
      member.user_id !== thread.maker_user_id &&
      ((readers ?? []).includes(member.user_id) || thread.members.includes(member.user_id)),
  );
  const save = async () => {
    if (busy) return;
    setBusy(true);
    setError("");
    const before = new Set(thread.members);
    const after = new Set(picked);
    try {
      for (const userId of picked)
        if (!before.has(userId))
          await threadAPI.setMember(place.spaceId, place.channelId, place.threadId, userId, true);
      for (const userId of before)
        if (userId !== thread.maker_user_id && !after.has(userId))
          await threadAPI.setMember(place.spaceId, place.channelId, place.threadId, userId, false);
      await loadChannel(place);
      onClose();
    } catch (cause) {
      await loadChannel(place);
      setError(cause instanceof Error ? cause.message : String(cause));
      setBusy(false);
    }
  };
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) onClose();
      }}
    >
      <DialogContent size="sm" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>Members</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <RowGroupStack>
            {readers === null ? (
              <PaneLoading label="Loading the channel's people" inline />
            ) : people.length ? (
              <SettingsSection title="People">
                {people.map((member) => (
                  <SettingsRow key={member.user_id} label={member.name}>
                    <Checkbox
                      aria-label={member.name}
                      checked={picked.includes(member.user_id)}
                      disabled={busy}
                      onCheckedChange={(checked) =>
                        setPicked((list) =>
                          checked
                            ? [...list, member.user_id]
                            : list.filter((id) => id !== member.user_id),
                        )
                      }
                    />
                  </SettingsRow>
                ))}
              </SettingsSection>
            ) : (
              <EmptyState inline title="Nobody else can read this channel" />
            )}
            {error ? <FieldError message={error} /> : null}
          </RowGroupStack>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={busy} onClick={() => void save()}>
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
