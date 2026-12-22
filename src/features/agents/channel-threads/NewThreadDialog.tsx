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
  FieldError,
  Input,
  RowGroupStack,
  useTouch,
} from "@misty/ui";

export interface NewThreadChoice {
  title: string;
  open: boolean;
  members: string[];
}

export function NewThreadDialog({
  initialTitle = "",
  onCreate,
  onClose,
}: {
  initialTitle?: string;
  onCreate(choice: NewThreadChoice): Promise<unknown>;
  onClose(): void;
}) {
  const touch = useTouch();
  const [open, setOpen] = useState(true);
  // The parent unmounts this form on close. Let the touch sheet finish its exit first.
  const close = () => (touch ? setOpen(false) : onClose());
  const [title, setTitle] = useState(initialTitle);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const create = async () => {
    if (busy || !open) return;
    setBusy(true);
    setError("");
    try {
      await onCreate({ title: title.trim(), open: true, members: [] });
      close();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
      setBusy(false);
    }
  };
  return (
    <Dialog
      open={open}
      onOpenChange={(open) => {
        if (!open && !busy) close();
      }}
    >
      <DialogContent
        size="sm"
        aria-describedby={undefined}
        hideClose={touch}
        onCloseAutoFocus={touch && !open ? onClose : undefined}
      >
        <DialogHeader>
          <DialogTitle>New thread</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <RowGroupStack>
            <Field label="Name">
              <Input
                autoFocus
                value={title}
                disabled={busy}
                onChange={(event) => setTitle(event.target.value)}
                onKeyDown={(event) => {
                  if (
                    event.key === "Enter" &&
                    !event.repeat &&
                    !event.nativeEvent.isComposing &&
                    event.keyCode !== 229
                  )
                    void create();
                }}
              />
            </Field>
            {error ? <FieldError message={error} /> : null}
          </RowGroupStack>
        </DialogBody>
        <DialogFooter
          className={
            touch
              ? "flex-row items-center justify-end [&>button]:min-h-11 [&>button]:px-5"
              : undefined
          }
        >
          <Button variant="quiet" disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button variant="primary" disabled={busy} onClick={() => void create()}>
            Create
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
