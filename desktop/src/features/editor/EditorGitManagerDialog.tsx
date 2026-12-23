import { useEffect, useState } from "react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  PaneLoading,
  notify,
} from "@misty/ui";
import { checkoutChanged } from "@/shared/lib/checkout_updates";
import { EditorRebaseDialog } from "./EditorRebaseDialog";
import { GitActionPreviewDialog } from "./GitActionPreviewDialog";
import {
  GitBisectAndWorktreesSection,
  GitRebaseAndResetSection,
  GitSubmodulesLfsAndLostSection,
} from "./GitAdvancedSections";
import { GitBranchesSection } from "./GitBranchesSection";
import {
  GitAmendAndRecoverySection,
  GitStashesSection,
  GitTagsAndRemotesSection,
} from "./GitExtrasSections";
import type { ProjectAccessClient } from "./project_access";
import { useGitManagerState } from "./use_git_manager_state";

export type GitManagerTab =
  | "branches"
  | "rebase"
  | "stashes"
  | "tags"
  | "remotes"
  | "bisect"
  | "submodulesLfs"
  | "amend"
  | "lost"
  | "recovery";

/**
 * Full Git management dialog for Editor: branches (with drag-to-merge/rebase), interactive rebase,
 * reset, stashes, tags, remotes, bisect, worktrees, submodules, LFS, amend, lost commit recovery,
 * and recovery point Undo.
 */
export function EditorGitManagerDialog({
  open,
  initialTab = "branches",
  initialRef,
  access,
  root,
  onClose,
}: {
  open: boolean;
  initialTab?: GitManagerTab;
  initialRef?: string;
  access: ProjectAccessClient;
  root: string;
  onClose(): void;
}) {
  const [tab, setTab] = useState<GitManagerTab>(initialTab);
  const [rebaseDialogOnto, setRebaseDialogOnto] = useState<string | null>(null);
  const state = useGitManagerState({ open, access, root });

  useEffect(() => {
    if (open) setTab(initialTab);
  }, [initialTab, open]);

  return (
    <>
      <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
        <DialogContent className="max-w-3xl">
          <DialogHeader>
            <DialogTitle>Git repository tools</DialogTitle>
          </DialogHeader>
          <DialogBody className="flex flex-col gap-3">
            <ChoiceGroup
              label="Git sections"
              size="sm"
              value={tab}
              onChange={(v) => setTab(v as GitManagerTab)}
              options={[
                { value: "branches", label: "Branches" },
                { value: "rebase", label: "Rebase & Reset" },
                { value: "stashes", label: "Stashes" },
                { value: "tags", label: "Tags" },
                { value: "remotes", label: "Remotes" },
                { value: "bisect", label: "Bisect & Worktrees" },
                { value: "submodulesLfs", label: "Submodules & LFS" },
                { value: "amend", label: "Amend" },
                { value: "lost", label: "Lost commits" },
                { value: "recovery", label: "Undo" },
              ]}
            />
            {state.loading && !state.branches ? (
              <PaneLoading inline label="Read repository state" />
            ) : (
              <div className="misty-scrollbar max-h-96 overflow-y-auto pr-1">
                {tab === "branches" ? (
                  <GitBranchesSection
                    snapshot={state.branches}
                    busy={state.busy}
                    initialStartPoint={initialRef}
                    onCreate={(name, start, co) =>
                      state.runAction(async () => {
                        await access.gitBranchCreate(name, start || null, co);
                        notify({ message: `Created branch ${name}.` });
                      })
                    }
                    onSwitch={(name) =>
                      state.runAction(async () => {
                        await access.gitSwitchBranch(name, false);
                        notify({ message: `Switched to ${name}.` });
                      })
                    }
                    onRequestPreview={state.openPreview}
                    onOpenInteractiveRebase={(onto) => setRebaseDialogOnto(onto)}
                  />
                ) : tab === "rebase" ? (
                  <GitRebaseAndResetSection
                    rebaseStatus={state.rebaseStatus}
                    initialRef={initialRef}
                    busy={state.busy}
                    onOpenInteractiveRebase={(onto) => setRebaseDialogOnto(onto)}
                    onRebaseContinue={() =>
                      state.runAction(async () => {
                        const res = await access.gitRebaseContinue();
                        state.announceMutation(res.outcome ?? "Continued rebase.", res);
                      })
                    }
                    onRebaseSkip={() =>
                      state.runAction(async () => {
                        const res = await access.gitRebaseSkip();
                        state.announceMutation(res.outcome ?? "Skipped commit.", res);
                      })
                    }
                    onRebaseAbort={() =>
                      state.runAction(async () => {
                        const res = await access.gitRebaseAbort();
                        notify({ message: res.outcome ?? "Aborted rebase." });
                      })
                    }
                    onRequestPreview={state.openPreview}
                  />
                ) : tab === "stashes" ? (
                  <GitStashesSection
                    stashes={state.stashes}
                    busy={state.busy}
                    onSave={(msg, untracked) =>
                      state.runAction(async () => {
                        await access.gitStashSave(msg || null, untracked);
                        notify({ message: "Saved changes to stash." });
                      })
                    }
                    onApply={(index, pop) =>
                      state.runAction(async () => {
                        const res = await access.gitStashApply(index, pop);
                        state.announceMutation(
                          pop ? `Popped stash@{${index}}.` : `Applied stash@{${index}}.`,
                          res,
                        );
                      })
                    }
                    onDrop={(index) =>
                      state.openPreview({
                        preview: { kind: "dropStash", index },
                        confirmLabel: "Drop stash",
                        danger: true,
                        execute: async () => undefined,
                      })
                    }
                  />
                ) : tab === "tags" || tab === "remotes" ? (
                  <GitTagsAndRemotesSection
                    mode={tab}
                    tags={state.tags}
                    remotes={state.remotes}
                    busy={state.busy}
                    initialTagTarget={initialRef}
                    onCreateTag={(name, target, msg) =>
                      state.runAction(async () => {
                        await access.gitTagCreate(name, target || null, msg || null);
                        notify({ message: `Created tag ${name}.` });
                      })
                    }
                    onDeleteTag={(name) =>
                      state.openPreview({
                        preview: { kind: "deleteTag", name },
                        confirmLabel: "Delete tag",
                        danger: true,
                        execute: async () => undefined,
                      })
                    }
                    onAddRemote={(name, url) =>
                      state.runAction(async () => {
                        await access.gitRemoteAdd(name, url);
                        notify({ message: `Added remote ${name}.` });
                      })
                    }
                    onRemoveRemote={(name) =>
                      state.runAction(async () => {
                        await access.gitRemoteRemove(name);
                        notify({ message: `Removed remote ${name}.` });
                      })
                    }
                    onFetchRemote={(name) =>
                      state.runAction(async () => {
                        await access.gitFetch(name, true);
                        notify({ message: `Fetched ${name}.` });
                      })
                    }
                    onForcePush={(remote) =>
                      state.openPreview({
                        preview: {
                          kind: "forcePush",
                          remote,
                          branch: state.branches?.current ?? null,
                        },
                        confirmLabel: "Safe force push",
                        danger: true,
                        execute: async () => undefined,
                      })
                    }
                  />
                ) : tab === "bisect" ? (
                  <GitBisectAndWorktreesSection
                    bisect={state.bisect}
                    worktrees={state.worktrees}
                    busy={state.busy}
                    onBisectStart={(bad, good) =>
                      state.runAction(async () => {
                        const next = await access.gitBisectStart(bad, good);
                        notify({ message: next.message || "Started Git bisect." });
                      })
                    }
                    onBisectMark={(verdict) =>
                      state.runAction(async () => {
                        const next = await access.gitBisectMark(verdict);
                        notify({ message: next.message || `Marked commit as ${verdict}.` });
                      })
                    }
                    onBisectReset={() =>
                      state.runAction(async () => {
                        await access.gitBisectReset();
                        notify({ message: "Ended Git bisect." });
                      })
                    }
                    onWorktreeAdd={(path, branch, createBranch) =>
                      state.runAction(async () => {
                        await access.gitWorktreeAdd(path, branch, createBranch);
                        notify({ message: `Added worktree at ${path}.` });
                      })
                    }
                    onWorktreeRemove={(path, force) =>
                      state.runAction(async () => {
                        const res = await access.gitWorktreeRemove(path, force);
                        state.announceMutation(`Removed worktree ${path}.`, res);
                      })
                    }
                  />
                ) : tab === "submodulesLfs" || tab === "lost" ? (
                  <GitSubmodulesLfsAndLostSection
                    mode={tab}
                    submodules={state.submodules}
                    lfs={state.lfs}
                    lostCommits={state.lostCommits}
                    busy={state.busy}
                    onUpdateSubmodules={() =>
                      state.runAction(async () => {
                        const msg = await access.gitSubmodulesUpdate(true);
                        notify({ message: msg });
                      })
                    }
                    onLfsPull={() =>
                      state.runAction(async () => {
                        const msg = await access.gitLfsPull();
                        notify({ message: msg });
                      })
                    }
                    onLfsTrack={(pattern) =>
                      state.runAction(async () => {
                        const msg = await access.gitLfsTrack(pattern);
                        notify({ message: msg || `Tracking ${pattern} with Git LFS.` });
                      })
                    }
                    onRecoverCommit={(sha, branchName) =>
                      state.runAction(async () => {
                        const res = await access.gitRecoverCommit(sha, branchName);
                        state.announceMutation(res.outcome ?? `Recovered ${sha.slice(0, 7)}.`, res);
                      })
                    }
                  />
                ) : (
                  <GitAmendAndRecoverySection
                    mode={tab}
                    points={state.points}
                    busy={state.busy}
                    onAmend={(msg, stageAll) =>
                      state.setPendingAction({
                        preview: { kind: "amend", stageAll },
                        confirmLabel: "Amend commit",
                        execute: async () => {
                          const res = await access.gitCommitAmend(msg || null, stageAll);
                          state.announceMutation("Amended last commit.", res);
                        },
                      })
                    }
                    onUndo={state.undoPoint}
                  />
                )}
              </div>
            )}
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" onClick={onClose}>
              Close
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <GitActionPreviewDialog
        open={Boolean(state.pendingAction)}
        access={access}
        request={state.pendingAction?.preview ?? null}
        confirmLabel={state.pendingAction?.confirmLabel ?? "Continue"}
        danger={state.pendingAction?.danger}
        busy={state.busy}
        onClose={() => state.setPendingAction(null)}
        onConfirm={() => {
          const action = state.pendingAction;
          if (!action) return;
          void state.runAction(async () => {
            await action.execute();
            state.setPendingAction(null);
          });
        }}
      />
      <EditorRebaseDialog
        open={Boolean(rebaseDialogOnto)}
        initialOnto={rebaseDialogOnto ?? "main"}
        access={access}
        onClose={() => setRebaseDialogOnto(null)}
        onComplete={(msg, res) => {
          checkoutChanged(root);
          void state.loadAll();
          state.announceMutation(msg, res);
        }}
      />
    </>
  );
}
