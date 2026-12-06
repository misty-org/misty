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
  Input,
} from "@misty/ui";
import { tasksAPI } from "./tasks_api";
import type { SpaceProject } from "./task_types";

const errorOf = (cause: unknown, fallback: string) =>
  cause instanceof Error ? cause.message : typeof cause === "string" ? cause : fallback;

export function NewProjectDialog({
  spaceId,
  onClose,
  onCreated,
}: {
  spaceId: string;
  onClose(): void;
  onCreated(project: SpaceProject): void;
}) {
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const ready = Boolean(name.trim());

  const create = async () => {
    if (!ready || busy) return;
    setBusy(true);
    setError("");
    try {
      const made = await tasksAPI.createProject(spaceId, { name: name.trim() });
      onCreated(made);
      onClose();
    } catch (cause) {
      setError(errorOf(cause, "The project couldn't be made. Try again."));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>New project</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <Field label="Name" error={error || undefined}>
            <Input
              autoFocus
              value={name}
              maxLength={80}
              onChange={(event) => setName(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void create();
              }}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!ready || busy} onClick={() => void create()}>
            Create project
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
