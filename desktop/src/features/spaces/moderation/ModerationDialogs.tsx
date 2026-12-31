import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  OptionSelect,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";

const deleteHistoryOptions = [
  { value: "0", label: "Don't delete any messages" },
  { value: "1", label: "Past hour" },
  { value: "24", label: "Past 24 hours" },
  { value: "168", label: "Past 7 days" },
] as const;

const timeoutDurationOptions = [
  { value: "300", label: "5 minutes" },
  { value: "600", label: "10 minutes" },
  { value: "3600", label: "1 hour" },
  { value: "86400", label: "1 day" },
  { value: "604800", label: "7 days" },
] as const;

export function BanMemberDialog({
  spaceId,
  userId,
  memberName,
  open,
  onOpenChange,
  onDone,
}: {
  spaceId: string;
  userId: string;
  memberName: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone?: () => void;
}) {
  const [reason, setReason] = useState("");
  const [deleteHours, setDeleteHours] = useState<"0" | "1" | "24" | "168">("0");
  const [saving, setSaving] = useState(false);

  const submit = async () => {
    if (saving) return;
    setSaving(true);
    try {
      const hours = Number(deleteHours) as 0 | 1 | 24 | 168;
      const result = await spacesAPI.banMember(spaceId, {
        user_id: userId,
        reason: reason.trim() || undefined,
        delete_message_hours: hours,
      });
      await useSpacesStore
        .getState()
        .loadMembers(spaceId)
        .catch(() => undefined);
      setReason("");
      setDeleteHours("0");
      onOpenChange(false);
      onDone?.();
      notify({
        message:
          result.deleted_messages > 0
            ? `Banned ${memberName} and removed ${result.deleted_messages} recent messages.`
            : `Banned ${memberName} from the Space.`,
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : `Could not ban ${memberName}.`,
        tone: "error",
      });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !saving && onOpenChange(next)}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{`Ban ${memberName}`}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <Text size="meta" tone="muted" wrap>
            They will be removed right away and cannot be invited or join again until unbanned.
          </Text>
          <Field label="Delete recent channel messages">
            <OptionSelect
              value={deleteHours}
              onValueChange={(value) => setDeleteHours(value as "0" | "1" | "24" | "168")}
              options={[...deleteHistoryOptions]}
            />
          </Field>
          <Field label="Reason (optional)">
            <Textarea
              value={reason}
              onChange={(event) => setReason(event.target.value)}
              placeholder="Recorded in the Space audit log and bans list"
              rows={2}
              maxLength={500}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={saving} onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button variant="danger" disabled={saving} onClick={() => void submit()}>
            Ban from Space
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function TimeoutMemberDialog({
  spaceId,
  userId,
  memberName,
  open,
  onOpenChange,
  onDone,
}: {
  spaceId: string;
  userId: string;
  memberName: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone?: () => void;
}) {
  const [duration, setDuration] = useState("600");
  const [reason, setReason] = useState("");
  const [saving, setSaving] = useState(false);

  const submit = async () => {
    if (saving) return;
    setSaving(true);
    try {
      await spacesAPI.setMemberTimeout(spaceId, userId, {
        duration_seconds: Number(duration),
        reason: reason.trim() || undefined,
      });
      await useSpacesStore
        .getState()
        .loadMembers(spaceId)
        .catch(() => undefined);
      setReason("");
      onOpenChange(false);
      onDone?.();
      notify({
        message: `Timed out ${memberName}.`,
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : `Could not time out ${memberName}.`,
        tone: "error",
      });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !saving && onOpenChange(next)}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{`Time out ${memberName}`}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <Text size="meta" tone="muted" wrap>
            They can still read channels, but cannot send messages, react or join calls until the
            timeout ends.
          </Text>
          <Field label="Duration">
            <OptionSelect
              value={duration}
              onValueChange={setDuration}
              options={[...timeoutDurationOptions]}
            />
          </Field>
          <Field label="Reason (optional)">
            <Textarea
              value={reason}
              onChange={(event) => setReason(event.target.value)}
              placeholder="Recorded in the Space audit log"
              rows={2}
              maxLength={500}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={saving} onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button variant="primary" disabled={saving} onClick={() => void submit()}>
            Apply timeout
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
