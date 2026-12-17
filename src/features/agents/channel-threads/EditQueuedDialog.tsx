import { useEffect, useRef, useState } from "react";
import { startQueuedEditLease, type QueuedEditor, type HoldState } from "./queued_edit_lease";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  PaneLoading,
  Textarea,
} from "@misty/ui";
import { threadPromptLengthError } from "./thread_body";

export function EditQueuedDialog({
  text,
  body,
  trigger,
  unavailable,
  editor,
  onSave,
  onClose,
}: {
  text: string;
  body: unknown;
  trigger: HTMLButtonElement | HTMLTextAreaElement;
  unavailable?: string;
  editor?: QueuedEditor;
  onSave(text: string): Promise<unknown>;
  onClose(): void;
}) {
  const [draft, setDraft] = useState(text);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const lease = useRef<ReturnType<typeof startQueuedEditLease> | undefined>(undefined);
  const [hold, setHold] = useState<HoldState>("waiting");
  useEffect(() => {
    if (!editor || unavailable) return;
    setHold("waiting");
    const pending = startQueuedEditLease(editor, setHold);
    lease.current = pending;
    return () => {
      pending.end();
      lease.current = undefined;
    };
  }, [editor, unavailable]);
  const blocked = !!editor && hold !== "held";
  const retry = editor && !unavailable && (hold === "offline" || hold === "busy");
  const reason = !editor
    ? undefined
    : hold === "busy"
      ? "Someone is editing this message on another device. Your draft stays here."
      : hold === "changed"
        ? "The queued message changed. Copy your draft and reopen it."
        : hold === "offline"
          ? "The edit hold couldn’t be verified. Your draft stays here."
          : undefined;
  const empty = !draft.trim();
  const invalid = threadPromptLengthError(draft.trim(), body);
  const save = async () => {
    if (busy || empty || unavailable || invalid || blocked) return;
    setBusy(true);
    setError("");
    try {
      if (editor) {
        if (!lease.current) throw Error("Reopen the queued message to edit it.");
        await lease.current.save(draft.trim());
      } else await onSave(draft.trim());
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
      <DialogContent
        size="sm"
        aria-describedby={undefined}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          if (trigger.isConnected && document.activeElement === document.body) trigger.focus();
        }}
      >
        <DialogHeader>
          <DialogTitle>Edit queued message</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <Field label="Message" error={unavailable || invalid || error || reason}>
            <Textarea
              autoFocus
              value={draft}
              readOnly={busy}
              rows={4}
              onChange={(event) => {
                setDraft(event.target.value);
                setError("");
              }}
              onKeyDown={(event) => {
                if (
                  event.key !== "Enter" ||
                  event.nativeEvent.isComposing ||
                  event.nativeEvent.keyCode === 229 ||
                  !(event.metaKey || event.ctrlKey)
                )
                  return;
                event.preventDefault();
                if (!event.repeat) void save();
              }}
            />
          </Field>
          {editor && hold === "waiting" && !unavailable && (
            <PaneLoading inline label="Checking edit access" />
          )}
        </DialogBody>
        <DialogFooter>
          {retry && (
            <Button
              variant="quiet"
              disabled={busy}
              onClick={() => {
                setError("");
                lease.current?.retry();
              }}
            >
              Retry edit
            </Button>
          )}
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={empty || busy || blocked || Boolean(unavailable || invalid)}
            onClick={() => void save()}
          >
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
