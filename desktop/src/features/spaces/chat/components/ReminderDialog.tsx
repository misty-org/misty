import { useState } from "react";
import {
  Button,
  DateTimeField,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  notify,
} from "@misty-ui/desktop";
import { spacesAPI } from "@features/spaces/api/api";

const presets = [
  { label: "15 minutes", ms: 15 * 60_000 },
  { label: "1 hour", ms: 60 * 60_000 },
  { label: "3 hours", ms: 3 * 60 * 60_000 },
  { label: "Tomorrow 9 AM", ms: 0 },
];

function presetTime(ms: number): number {
  if (ms > 0) return Date.now() + ms;
  const tomorrow = new Date();
  tomorrow.setDate(tomorrow.getDate() + 1);
  tomorrow.setHours(9, 0, 0, 0);
  return tomorrow.getTime();
}

/** Asks the server to remind this person of a message, and says how it went. True when it is set. */
export async function remindOfMessage(
  spaceId: string,
  messageId: string,
  at: number,
  note: string,
): Promise<boolean> {
  try {
    const created = await spacesAPI.createReminder({
      space_id: spaceId,
      message_id: messageId,
      remind_at: new Date(at).toISOString(),
      note: note || undefined,
    });
    notify({
      message: "Reminder set.",
      action: {
        label: "Undo",
        onSelect: () => {
          void spacesAPI.deleteReminder(created.id).catch(() => undefined);
        },
      },
    });
    return true;
  } catch (error) {
    notify({
      message: error instanceof Error ? error.message : "Could not set reminder.",
      tone: "error",
    });
    return false;
  }
}

export function ReminderDialog({
  title,
  spaceId,
  messageId,
  open,
  onOpenChange,
  at,
  onAt,
  note,
  onNote,
}: {
  title: string;
  spaceId: string;
  messageId?: string;
  open: boolean;
  onOpenChange(next: boolean): void;
  at: number | null;
  onAt(next: number | null): void;
  note: string;
  onNote(next: string): void;
}) {
  const [saving, setSaving] = useState(false);
  const save = async () => {
    if (!at || !messageId) return;
    setSaving(true);
    if (await remindOfMessage(spaceId, messageId, at, note.trim())) onOpenChange(false);
    setSaving(false);
  };
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <div className="flex flex-wrap gap-1.5">
            {presets.map((preset) => (
              <Button
                key={preset.label}
                type="button"
                variant="secondary"
                onClick={() => onAt(presetTime(preset.ms))}
              >
                {preset.label}
              </Button>
            ))}
          </div>
          <Field label="When">
            <DateTimeField value={at} onChange={onAt} />
          </Field>
          <Field label="Note (optional)">
            <Input
              value={note}
              onChange={(event) => onNote(event.target.value)}
              maxLength={200}
              placeholder="Follow up on this"
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button type="button" variant="quiet" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button
            type="button"
            variant="primary"
            disabled={!at || !messageId || at <= Date.now() + 15_000 || saving}
            onClick={() => void save()}
          >
            Set reminder
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
