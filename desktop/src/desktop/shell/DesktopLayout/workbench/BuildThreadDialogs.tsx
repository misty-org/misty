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
  Field,
  FieldError,
  Input,
  Text,
} from "@misty/ui";
import { useSessionRegistry } from "@/features/sessions";
import { removeBuildThread, type BuildThread } from "./build_threads";
import { forgetSavedConversation } from "./workspaces/session_saving";
import { failureText, removeWorktree } from "./worktrees";

export function RenameBuildItemDialog({
  open,
  title,
  initialValue,
  onClose,
  onSave,
}: {
  open: boolean;
  title: string;
  initialValue: string;
  onClose(): void;
  onSave(nextName: string): void;
}) {
  const [value, setValue] = useState(initialValue);

  useEffect(() => {
    if (open) setValue(initialValue);
  }, [open, initialValue]);

  const submit = () => {
    const trimmed = value.trim();
    if (!trimmed) return;
    onSave(trimmed);
    onClose();
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <Field label="Name">
            <Input
              value={value}
              onChange={(event) => setValue(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  submit();
                }
              }}
              autoFocus
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!value.trim()} onClick={submit}>
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function DeleteBuildThreadDialog({
  account,
  scope,
  thread,
  onClose,
}: {
  account: string;
  scope: string;
  thread: BuildThread | null;
  onClose(): void;
}) {
  const isWorktree = Boolean(
    thread && thread.worktreeMode === "worktree" && thread.checkoutPath !== thread.folderPath,
  );
  const [cleanWorktree, setCleanWorktree] = useState(true);
  const [needsForce, setNeedsForce] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setCleanWorktree(true);
    setNeedsForce(false);
    setBusy(false);
    setError(null);
  }, [thread?.id]);

  const confirm = async (force: boolean) => {
    if (!thread || busy) return;
    setBusy(true);
    setError(null);
    try {
      if (isWorktree && cleanWorktree && account) {
        await removeWorktree(account, thread.checkoutPath, force);
      }
      removeBuildThread(scope, thread.id);
      await forgetSavedConversation(account, thread.id).catch(() => undefined);
      useSessionRegistry.getState().archiveSession(thread.id);
      onClose();
    } catch (cause) {
      const message = failureText(cause);
      setError(message);
      if (isWorktree && cleanWorktree && !force) {
        setNeedsForce(true);
      }
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={Boolean(thread)} onOpenChange={(next) => !next && !busy && onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Delete “{thread?.title ?? "thread"}”?</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-3">
            <Text size="meta" tone="muted" wrap>
              This removes the thread from Build. Your repository files stay intact unless you
              choose to remove its isolated worktree below.
            </Text>
            {isWorktree && thread ? (
              <label className="flex cursor-pointer items-start gap-2.5">
                <Checkbox
                  checked={cleanWorktree}
                  disabled={busy}
                  onCheckedChange={(checked) => {
                    setCleanWorktree(checked === true);
                    setNeedsForce(false);
                    setError(null);
                  }}
                />
                <Text size="meta" wrap>
                  Also remove worktree{thread.worktreeBranch ? ` (${thread.worktreeBranch})` : ""}
                </Text>
              </label>
            ) : null}
            {error ? <FieldError message={error} /> : null}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          {needsForce ? (
            <Button variant="danger" disabled={busy} onClick={() => void confirm(true)}>
              Force remove
            </Button>
          ) : (
            <Button variant="danger" disabled={busy} onClick={() => void confirm(false)}>
              Delete
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
