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
  Textarea,
} from "@misty/ui";

export function EditQueuedDialog({
  text,
  onSave,
  onClose,
}: {
  text: string;
  onSave(text: string): Promise<unknown>;
  onClose(): void;
}) {
  const [draft, setDraft] = useState(text);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const empty = !draft.trim();
  const save = async () => {
    if (busy || empty) return;
    setBusy(true);
    setError("");
    try {
      await onSave(draft.trim());
      onClose();
    } catch (cause) {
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
          <DialogTitle>Edit queued message</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <Field label="Message" error={error}>
            <Textarea
              autoFocus
              value={draft}
              disabled={busy}
              rows={4}
              onChange={(event) => {
                setDraft(event.target.value);
                setError("");
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) void save();
              }}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={empty || busy} onClick={() => void save()}>
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
