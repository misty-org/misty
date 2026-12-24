import { useLayoutEffect, useRef, useState } from "react";
import {
  Button,
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  PaneLoading,
  Text,
} from "@misty/ui";
import { WorktreeBranchFields, useWorktreeCreation } from "./WorktreeBranchFields";
import { spaceWindow } from "@/features/app-windows";
import { hostOf, pathOf } from "@misty/work/project/remote_folder";
import { pickWorkspaceFolder } from "./workspaces/workspace_folder";
import {
  addWorktree,
  worktreeFolderName,
  worktreePath,
  failureText,
  type LinkedRepository,
  type WorktreeInfo,
} from "./worktrees";

export function WorktreeDialog({
  account,
  repo,
  onClose,
  onCreated,
}: {
  account: string;
  repo: LinkedRepository;
  onClose(): void;
  onCreated(created: WorktreeInfo): void;
}) {
  const mounted = useRef(false);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const [parent, setParent] = useState("");
  const creation = useWorktreeCreation({
    account,
    path: repo.path,
    scope: repo.id,
    newBranch: true,
  });
  const { branch } = creation;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const pick = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const spaceId = spaceWindow().spaceId;
      const folder = await pickWorkspaceFolder(
        account,
        spaceId,
        () => mounted.current && spaceWindow().spaceId === spaceId,
        "Choose a worktree parent folder",
        hostOf(repo.path),
      );
      if (folder) {
        setParent(folder.path);
        setError("");
      }
    } catch (cause) {
      if (mounted.current) setError(failureText(cause));
    } finally {
      if (mounted.current) setBusy(false);
    }
  };
  const create = async () => {
    if (!parent || !creation.valid || busy) return;
    setBusy(true);
    try {
      const created = await addWorktree(account, repo.path, parent, branch.trim(), {
        directory: worktreeFolderName(branch),
        base: creation.base.trim(),
      });
      if (mounted.current) onCreated(created);
    } catch (cause) {
      setError(failureText(cause));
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
      <DialogContent>
        <DialogHeader>
          <DialogTitle>New worktree for {repo.name}</DialogTitle>
        </DialogHeader>
        <Text size="meta" tone="muted" wrap>
          Creates a new branch in a separate folder. Linking a new parent lets your agents read and
          change files in that folder.
        </Text>
        <WorktreeBranchFields creation={creation} disabled={busy} label="Branch name" />
        <Button disabled={busy} onClick={() => void pick()}>
          Choose linked parent folder
        </Button>
        {parent && (
          <Text size="meta" wrap>
            {pathOf(worktreePath(parent, worktreeFolderName(branch)))}
          </Text>
        )}
        {error && <FieldError message={error} />}
        {busy && <PaneLoading inline label="Preparing worktree" />}
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={busy || !creation.valid || !parent}
            onClick={() => void create()}
          >
            Create worktree
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
