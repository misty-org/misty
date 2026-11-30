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
import { tasksApi } from "./tasks_api";
import type { SpaceProject } from "./task_types";

const repoPattern = /^(?:https:\/\/github\.com\/)?([\w.-]+\/[\w.-]+?)(?:\.git)?\/?$/;

export function NewProjectDialog({
  spaceId,
  onClose,
  onCreated,
}: {
  spaceId: string;
  onClose(): void;
  onCreated(project: SpaceProject): void;
}) {
  const [repo, setRepo] = useState("");
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const match = repoPattern.exec(repo.trim());

  const create = async () => {
    if (!match || busy) return;
    setBusy(true);
    setError("");
    try {
      const made = await tasksApi.createProject(spaceId, {
        github_repo: match[1],
        ...(name.trim() ? { name: name.trim() } : {}),
      });
      onCreated(made);
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The project couldn't be made. Try again.");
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
          <Field
            label="GitHub repository"
            error={
              repo && !match
                ? "Use owner/repository, or paste its GitHub address."
                : error || undefined
            }
          >
            <Input
              autoFocus
              value={repo}
              placeholder="owner/repository"
              onChange={(event) => setRepo(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void create();
              }}
            />
          </Field>
          <Field label="Name">
            <Input
              value={name}
              maxLength={80}
              placeholder={match ? match[1].split("/")[1] : "Same as the repository"}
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
          <Button variant="primary" disabled={!match || busy} onClick={() => void create()}>
            Create project
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
