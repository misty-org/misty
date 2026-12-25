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
  notify,
} from "@misty/ui";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { readWorkspaceFolder } from "./workspaces/workspace_folder";
import { addLocalRepository } from "./repository_registry";
import { failureText } from "./worktrees";

export async function admitLocalFolder(account: string, scope: string, rawPath: string) {
  const path = rawPath.trim();
  if (!path) return;
  let isGit = false;
  let canonical = path;
  if (hasTauriInternals() && account) {
    try {
      const folder = await readWorkspaceFolder(account, path);
      canonical = folder.path;
      isGit = Boolean(folder.git);
    } catch (error) {
      if (failureText(error) === "That path isn't in a linked folder.") {
        notify({ message: "Use Add folder to grant Misty access to this folder." });
        return undefined;
      }
      isGit = false;
    }
  }
  return addLocalRepository(scope, { path: canonical, isGit });
}

export function CloneRepositoryDialog({
  open,
  account,
  scope,
  onClose,
  onCloned,
}: {
  open: boolean;
  account: string;
  scope: string;
  onClose(): void;
  onCloned(): void;
}) {
  const [url, setUrl] = useState("");
  const [busy, setBusy] = useState(false);

  const submit = async () => {
    const trimmed = url.trim();
    if (!trimmed || busy) return;
    setBusy(true);
    try {
      const result = await invoke<{ remote_key: string; path: string } | null>("repository_clone", {
        account,
        url: trimmed,
      });
      if (!result) return;
      if (result.path) {
        addLocalRepository(scope, { path: result.path, isGit: true });
      }
      setUrl("");
      onCloned();
      onClose();
    } catch (error) {
      notify({ tone: "error", message: failureText(error) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Clone repository</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <Field label="Repository URL">
            <Input
              value={url}
              onChange={(event) => setUrl(event.target.value)}
              placeholder="https://github.com/org/repo.git"
              autoFocus
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" onClick={onClose} disabled={busy}>
            Cancel
          </Button>
          <Button variant="primary" onClick={() => void submit()} disabled={busy || !url.trim()}>
            Clone
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
