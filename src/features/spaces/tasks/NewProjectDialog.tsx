import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  Input,
  notify,
  SettingsRow,
  SettingsSection,
  useTouch,
} from "@misty/ui";
import { addGettingStarted } from "./getting_started";
import { tasksAPI } from "./tasks_api";
import type { SpaceProject } from "./task_types";

export function NewProjectDialog({
  spaceId,
  guided,
  me,
  onClose,
  onCreated,
}: {
  spaceId: string;
  guided: boolean;
  me?: string;
  onClose(): void;
  onCreated(project: SpaceProject): void;
}) {
  const touch = useTouch();
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const ready = Boolean(name.trim());

  const create = async () => {
    if (!ready || busy) return;
    setBusy(true);
    setError("");
    let project: SpaceProject;
    try {
      project = await tasksAPI.createProject(spaceId, { name: name.trim() });
    } catch (cause) {
      setError(
        cause instanceof Error && cause.message
          ? cause.message
          : "The project couldn't be made. Try again.",
      );
      setBusy(false);
      return;
    }
    setBusy(false);
    onClose();
    onCreated(project);
    if (guided)
      void addGettingStarted(spaceId, project.id, { assignee: me }).catch(() =>
        notify({ message: "The getting-started tasks couldn't be added.", tone: "error" }),
      );
  };

  const leave = () => {
    if (!busy) onClose();
  };

  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : leave())}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>New project</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-2">
          <SettingsSection>
            <SettingsRow label="Name" stacked={touch}>
              <Input
                className={touch ? "w-full" : "w-56 @max-[24rem]/settings:w-full"}
                value={name}
                maxLength={80}
                autoFocus
                disabled={busy}
                onChange={(event) => {
                  setName(event.target.value);
                  setError("");
                }}
                onKeyDown={(event) => {
                  if (event.key === "Enter") void create();
                }}
              />
            </SettingsRow>
          </SettingsSection>
          {error ? <FieldError message={error} /> : null}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={leave}>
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
