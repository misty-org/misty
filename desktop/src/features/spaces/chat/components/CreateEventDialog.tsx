import { useEffect, useState } from "react";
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
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";

export function CreateEventDialog({
  spaceId,
  conversationId,
  open,
  onOpenChange,
}: {
  spaceId: string;
  conversationId?: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const [title, setTitle] = useState("");
  const [startsAt, setStartsAt] = useState<number | null>(null);
  const [endsAt, setEndsAt] = useState<number | null>(null);
  const [location, setLocation] = useState("");
  const [description, setDescription] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    const nextHour = Math.ceil((Date.now() + 30 * 60_000) / (30 * 60_000)) * (30 * 60_000);
    setStartsAt(nextHour);
    setEndsAt(nextHour + 60 * 60_000);
  }, [open]);

  const reset = () => {
    setTitle("");
    setLocation("");
    setDescription("");
  };

  const canSubmit =
    title.trim().length > 0 &&
    Boolean(startsAt) &&
    (!endsAt || !startsAt || endsAt > startsAt) &&
    !saving;

  const handleSubmit = async () => {
    if (!canSubmit || !startsAt) return;
    setSaving(true);
    try {
      await spacesAPI.createSpaceEvent(spaceId, {
        conversation_id: conversationId || undefined,
        title: title.trim(),
        description: description.trim() || undefined,
        location: location.trim() || undefined,
        starts_at: new Date(startsAt).toISOString(),
        ends_at: endsAt ? new Date(endsAt).toISOString() : undefined,
      });
      reset();
      onOpenChange(false);
      notify({ message: "Event posted and added to your Calendar." });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not create event.",
        tone: "error",
      });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) reset();
        onOpenChange(next);
      }}
    >
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Create event</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <Field label="Title">
            <Input
              autoFocus
              value={title}
              onChange={(event) => setTitle(event.target.value)}
              maxLength={200}
              placeholder="Design review"
            />
          </Field>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <Field label="Starts">
              <DateTimeField value={startsAt} onChange={setStartsAt} />
            </Field>
            <Field label="Ends (optional)">
              <DateTimeField value={endsAt} onChange={setEndsAt} />
            </Field>
          </div>
          <Field label="Location or link (optional)">
            <Input
              value={location}
              onChange={(event) => setLocation(event.target.value)}
              maxLength={300}
              placeholder="Voice room or meeting link"
            />
          </Field>
          <Field label="Details (optional)">
            <Textarea
              rows={3}
              value={description}
              onChange={(event) => setDescription(event.target.value)}
              maxLength={2000}
              placeholder="Agenda, notes or what to prepare"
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
            disabled={!canSubmit}
            onClick={() => void handleSubmit()}
          >
            Post event
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
