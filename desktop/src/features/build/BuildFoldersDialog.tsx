import { useEffect, useState } from "react";
import { Folder, FolderGit2, FolderPlus, GitBranch, Trash2 } from "lucide-react";
import {
  Badge,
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
  IconButton,
  Input,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Spinner,
  Text,
  notify,
} from "@misty-ui/desktop";
import { addMachineRepository } from "@misty/agent-kit/build/machines";
import { diskPathOf } from "@misty/core/project/remoteFolder";
import { disk } from "@features/files/access";
import { reloadFolderGrants } from "@features/agents/toolHost";
import { invoke } from "@api/native/invoke";
import type { BuildCheckoutMode, BuildExtraFolder, BuildThread } from "./buildThreads";
import { updateBuildThread } from "./buildThreads";
import { FolderRunPlace } from "./machine/FolderRunPlace";
import { useMachineChat } from "./machine/useMachine";
import { useRepositoryRegistry } from "./repositoryRegistry";
import {
  addRepoWorktreeUnique,
  failureText,
  generateWorktreeSlug,
  type WorktreeInfo,
} from "./worktrees";

export function BuildFoldersDialog({
  open,
  account,
  scope,
  thread,
  onClose,
}: {
  open: boolean;
  account: string;
  scope: string;
  thread: BuildThread;
  onClose(): void;
}) {
  const repos = useRepositoryRegistry(scope);
  const machineChat = useMachineChat(thread);
  const primary = repos.find((repo) => repo.id === thread.folderId);
  const attached = thread.extraFolders ?? [];
  const availableRepos = repos.filter(
    (repo) =>
      repo.path !== thread.folderPath && !attached.some((extra) => extra.folderPath === repo.path),
  );

  const [pickedRepoId, setPickedRepoId] = useState("");
  const [mode, setMode] = useState<BuildCheckoutMode>("local");
  const [branch, setBranch] = useState("");
  const [baseBranch, setBaseBranch] = useState("");
  const [carryUncommitted, setCarryUncommitted] = useState(false);
  const [existingWorktrees, setExistingWorktrees] = useState<WorktreeInfo[]>([]);
  const [selectedExisting, setSelectedExisting] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const pickedRepo = availableRepos.find((r) => r.id === pickedRepoId) ?? availableRepos[0];

  useEffect(() => {
    if (!open) return;
    setError(null);
    setMode("local");
    setBranch("");
    setBaseBranch("");
    setCarryUncommitted(false);
    setSelectedExisting("");
    if (availableRepos[0] && !availableRepos.some((r) => r.id === pickedRepoId)) {
      setPickedRepoId(availableRepos[0].id);
    }
  }, [availableRepos, open, pickedRepoId]);

  useEffect(() => {
    if (!open || !pickedRepo?.isGit || !account) {
      setExistingWorktrees([]);
      return;
    }
    let active = true;
    void invoke<WorktreeInfo[]>("host_worktree_list", {
      account,
      repo: pickedRepo.path,
    })
      .then((list) => {
        if (!active) return;
        const nonMain = list.filter((w) => !w.main && !w.bare);
        setExistingWorktrees(nonMain);
        setSelectedExisting(nonMain[0]?.path ?? "");
      })
      .catch(() => {
        if (active) setExistingWorktrees([]);
      });
    return () => {
      active = false;
    };
  }, [account, open, pickedRepo?.isGit, pickedRepo?.path]);

  const attachFolder = async () => {
    if (!pickedRepo || busy) return;
    setBusy(true);
    setError(null);
    try {
      let checkoutPath = pickedRepo.path;
      let resolvedBranch: string | undefined;
      if (mode === "worktree" && pickedRepo.isGit) {
        const desired = branch.trim() || `build/${generateWorktreeSlug()}`;
        const created = await addRepoWorktreeUnique(account, pickedRepo.path, desired, {
          base: baseBranch.trim() || undefined,
        });
        checkoutPath = created.worktree.path;
        resolvedBranch = created.worktree.branch?.replace(/^refs\/heads\//, "") || created.branch;
        if (carryUncommitted) {
          await invoke("host_worktree_carry_uncommitted", {
            account,
            sourceRepo: pickedRepo.path,
            targetWorktree: checkoutPath,
          });
        }
      } else if (mode === "existing_worktree" && pickedRepo.isGit) {
        const wt = existingWorktrees.find((item) => item.path === selectedExisting);
        if (!wt) {
          throw new Error("Choose an existing worktree on disk.");
        }
        checkoutPath = wt.path;
        resolvedBranch = wt.branch?.replace(/^refs\/heads\//, "") || undefined;
      }

      await disk.giveFolder({
        agentId: thread.id,
        path: checkoutPath,
        writes: true,
      });
      await reloadFolderGrants();
      // A chat with its own computer works there, so the folder has to be copied into it too.
      if (thread.worktreeMode === "machine")
        await addMachineRepository(
          { conversation: thread.id, folder: diskPathOf(checkoutPath) },
          machineChat.host,
        );

      const nextExtra: BuildExtraFolder = {
        id: `ef_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`,
        folderId: pickedRepo.id,
        folderPath: pickedRepo.path,
        checkoutPath,
        worktreeMode: pickedRepo.isGit ? mode : "local",
        ...(resolvedBranch ? { worktreeBranch: resolvedBranch } : {}),
        ...(baseBranch.trim() ? { baseBranch: baseBranch.trim() } : {}),
        ...(carryUncommitted ? { carryUncommitted: true } : {}),
      };
      updateBuildThread(scope, thread.id, { extraFolders: [...attached, nextExtra] }, false);
      setBranch("");
      setBaseBranch("");
      setCarryUncommitted(false);
      notify({ message: `Added ${pickedRepo.name} to this thread.` });
    } catch (cause) {
      setError(failureText(cause));
    } finally {
      setBusy(false);
    }
  };

  const detachFolder = (extra: BuildExtraFolder) => {
    const next = attached.filter((item) => item.id !== extra.id);
    updateBuildThread(scope, thread.id, { extraFolders: next }, false);
    void disk
      .folderGrants(thread.id)
      .then((grants) => {
        const match = grants.find((g) => g.root === extra.checkoutPath);
        if (match) return disk.removeFolderGrant(match.id).then(reloadFolderGrants);
      })
      .catch(() => undefined);
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && !busy && onClose()}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Folders in this thread</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-4">
            <div className="flex flex-col gap-1.5">
              <Text size="caption" tone="muted" weight="medium">
                Active folders
              </Text>
              <div className="flex items-center justify-between gap-2 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] px-2.5 py-2">
                <div className="flex min-w-0 items-center gap-2">
                  <Text bare tone="muted" className="shrink-0">
                    <Folder aria-hidden="true" />
                  </Text>
                  <div className="min-w-0">
                    <Text size="meta">
                      {thread.folderPath.split(/[\\/]/).filter(Boolean).pop() ?? thread.folderPath}
                    </Text>
                    <Text size="caption" tone="muted">
                      {thread.worktreeMode === "machine"
                        ? "Runs in its own computer"
                        : `Primary, ${thread.worktreeBranch || thread.worktreeMode}`}
                    </Text>
                  </div>
                </div>
                <Badge>Primary</Badge>
              </div>
              {attached.map((extra) => {
                const name =
                  extra.folderPath.split(/[\\/]/).filter(Boolean).pop() ?? extra.folderPath;
                return (
                  <div
                    key={extra.id}
                    className="flex items-center justify-between gap-2 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] px-2.5 py-2"
                  >
                    <div className="flex min-w-0 items-center gap-2">
                      {extra.worktreeMode === "local" ? (
                        <Text bare tone="muted" className="shrink-0">
                          <GitBranch aria-hidden="true" />
                        </Text>
                      ) : (
                        <FolderGit2 className="text-tone-blue" aria-hidden="true" />
                      )}
                      <div className="min-w-0">
                        <Text size="meta">{name}</Text>
                        <Text size="caption" tone="muted">
                          {extra.worktreeMode === "local"
                            ? "Local checkout"
                            : extra.worktreeMode === "existing_worktree"
                              ? `Existing worktree (${extra.worktreeBranch || extra.checkoutPath.split(/[\\/]/).pop()})`
                              : `Worktree (${extra.worktreeBranch || "branch"})`}
                        </Text>
                      </div>
                    </div>
                    <IconButton
                      label={`Remove ${name} from thread`}
                      disabled={busy}
                      onClick={() => detachFolder(extra)}
                    >
                      <Trash2 />
                    </IconButton>
                  </div>
                );
              })}
            </div>

            <FolderRunPlace
              folderPath={thread.folderPath}
              name={
                primary?.name ??
                thread.folderPath.split(/[\\/]/).filter(Boolean).pop() ??
                "this folder"
              }
              git={Boolean(primary?.isGit)}
            />

            {availableRepos.length > 0 ? (
              <div className="flex flex-col gap-3 border-t border-[var(--workbench-divider)] pt-3">
                <Text size="caption" tone="muted" weight="medium">
                  Add another folder
                </Text>
                <Field label="Folder">
                  <Select
                    value={pickedRepo?.id ?? ""}
                    disabled={busy}
                    onValueChange={setPickedRepoId}
                  >
                    <SelectTrigger aria-label="Folder to add">
                      <SelectValue placeholder="Choose a folder" />
                    </SelectTrigger>
                    <SelectContent>
                      {availableRepos.map((repo) => (
                        <SelectItem key={repo.id} value={repo.id} label={repo.name} />
                      ))}
                    </SelectContent>
                  </Select>
                </Field>
                {pickedRepo?.isGit ? (
                  <>
                    <Field label="Checkout">
                      <Select
                        value={mode}
                        disabled={busy}
                        onValueChange={(next) => {
                          if (
                            next === "local" ||
                            next === "worktree" ||
                            next === "existing_worktree"
                          ) {
                            setMode(next);
                          }
                        }}
                      >
                        <SelectTrigger aria-label="Checkout mode">
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          <SelectItem value="local" label="Local checkout" />
                          <SelectItem value="worktree" label="New worktree (.worktrees)" />
                          <SelectItem
                            value="existing_worktree"
                            disabled={existingWorktrees.length === 0}
                            label={`Existing worktree (${existingWorktrees.length})`}
                          />
                        </SelectContent>
                      </Select>
                    </Field>
                    {mode === "worktree" ? (
                      <>
                        <Field label="Branch name">
                          <Input
                            value={branch}
                            disabled={busy}
                            placeholder="Leave blank for automatic name"
                            onChange={(e) => setBranch(e.target.value)}
                          />
                        </Field>
                        <Field label="Start from branch or commit (optional)">
                          <Input
                            value={baseBranch}
                            disabled={busy}
                            placeholder="Current HEAD (or e.g. origin/main)"
                            onChange={(e) => setBaseBranch(e.target.value)}
                          />
                        </Field>
                        <label className="flex cursor-pointer items-center gap-2">
                          <Checkbox
                            checked={carryUncommitted}
                            disabled={busy}
                            onCheckedChange={(v) => setCarryUncommitted(v === true)}
                          />
                          <Text size="meta">Carry uncommitted changes into the new worktree</Text>
                        </label>
                      </>
                    ) : null}
                    {mode === "existing_worktree" ? (
                      <Field label="Existing worktree">
                        <Select
                          value={selectedExisting}
                          disabled={busy || existingWorktrees.length === 0}
                          onValueChange={setSelectedExisting}
                        >
                          <SelectTrigger aria-label="Existing worktree">
                            <SelectValue placeholder="Choose a worktree" />
                          </SelectTrigger>
                          <SelectContent>
                            {existingWorktrees.map((wt) => (
                              <SelectItem
                                key={wt.path}
                                value={wt.path}
                                label={`${wt.branch?.replace(/^refs\/heads\//, "") || "detached"} — ${wt.path.split(/[\\/]/).filter(Boolean).pop() ?? ""}`}
                              />
                            ))}
                          </SelectContent>
                        </Select>
                      </Field>
                    ) : null}
                  </>
                ) : null}
                {error ? <FieldError message={error} /> : null}
                <div className="flex items-center justify-end gap-2">
                  {busy ? <Spinner label="Adding the folder" /> : null}
                  <Button
                    variant="secondary"
                    icon={FolderPlus}
                    disabled={busy || !pickedRepo}
                    onClick={() => void attachFolder()}
                  >
                    Add folder
                  </Button>
                </div>
              </div>
            ) : (
              <Text size="caption" tone="muted" wrap>
                Add more folders to Build from the sidebar to attach them alongside this thread.
              </Text>
            )}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" disabled={busy} onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
