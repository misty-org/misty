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
} from "@misty/ui";
import { EditorRebaseDialog } from "./EditorRebaseDialog";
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
import { GitUnfinishedBar } from "./GitUnfinishedBar";
import type { ProjectAccessClient, ProjectGitPreviewRequest } from "./project_access";
import { useGitActions } from "./use_git_actions";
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

/** Everything Git beyond staging and history, for Editor. */
export function EditorGitManagerDialog({
  open,
  initialTab = "branches",
  initialRef,
  access,
  root,
  hasPendingEdits,
  onClose,
}: {
  open: boolean;
  initialTab?: GitManagerTab;
  initialRef?: string;
  access: ProjectAccessClient;
  root: string;
  hasPendingEdits?(): boolean;
  onClose(): void;
}) {
  const [tab, setTab] = useState<GitManagerTab>(initialTab);
  const [rebasing, setRebasing] = useState<{ onto: string; branch?: string } | null>(null);
  const git = useGitActions({ access, root, hasPendingEdits });
  const { state, lostCommits } = useGitManagerState({
    open,
    lost: tab === "lost",
    access,
    root,
  });

  useEffect(() => {
    if (open) setTab(initialTab);
  }, [initialTab, open]);

  const preview = (next: ProjectGitPreviewRequest) => git.ask({ preview: next });
  const planRebase = (onto: string, branch?: string) => setRebasing({ onto, branch });
  const busy = git.busy;

  return (
    <>
      <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
        <DialogContent size="lg" className="max-w-3xl">
          <DialogHeader>
            <DialogTitle>Git</DialogTitle>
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
            {open ? <GitUnfinishedBar access={access} root={root} git={git} /> : null}
            {!state ? (
              <PaneLoading inline label="Read repository state" />
            ) : (
              <div className="misty-scrollbar max-h-96 overflow-y-auto pr-1">
                {tab === "branches" ? (
                  <GitBranchesSection
                    snapshot={state.branches}
                    busy={busy}
                    initialStartPoint={initialRef}
                    onCreate={(name, start, switchTo) =>
                      git.run(
                        async () => {
                          await access.gitBranchCreate(name, start || null, switchTo);
                          return { said: `Created branch ${name}.` };
                        },
                        { changesFiles: switchTo },
                      )
                    }
                    onSwitch={(name) =>
                      git.run(
                        async () => {
                          await access.gitSwitchBranch(name, false);
                          return { said: `Switched to ${name}.` };
                        },
                        { changesFiles: true },
                      )
                    }
                    onPreview={preview}
                    onPlanRebase={planRebase}
                  />
                ) : tab === "rebase" ? (
                  <GitRebaseAndResetSection
                    initialRef={initialRef}
                    busy={busy}
                    onPlanRebase={planRebase}
                    onPreview={preview}
                  />
                ) : tab === "stashes" ? (
                  <GitStashesSection
                    stashes={state.stashes}
                    busy={busy}
                    onSave={(message, untracked) =>
                      git.run(
                        async () => {
                          await access.gitStashSave(message || null, untracked);
                          return { said: "Stashed your changes." };
                        },
                        { changesFiles: true },
                      )
                    }
                    onApply={(stash, pop) =>
                      git.run(
                        async () => {
                          const result = await access.gitStashApply(stash.index, pop, stash.oid);
                          return {
                            said:
                              result.conflictedFiles.length > 0
                                ? "The stash conflicts with your files. Resolve them in Changes. The stash stays in the list."
                                : pop
                                  ? "Applied the stash and took it off the list."
                                  : "Applied the stash.",
                            result,
                          };
                        },
                        { changesFiles: true },
                      )
                    }
                    onDrop={(index) => preview({ kind: "dropStash", index })}
                  />
                ) : tab === "tags" || tab === "remotes" ? (
                  <GitTagsAndRemotesSection
                    mode={tab}
                    tags={state.tags}
                    remotes={state.remotes}
                    busy={busy}
                    initialTagTarget={initialRef}
                    onCreateTag={(name, target, message) =>
                      git.run(async () => {
                        await access.gitTagCreate(name, target || null, message || null);
                        return { said: `Created tag ${name}.` };
                      })
                    }
                    onDeleteTag={(name) => preview({ kind: "deleteTag", name })}
                    onPushTag={(name, remote) =>
                      git.run(async () => {
                        const result = await access.gitTagPush(name, remote);
                        return { said: result.outcome ?? `Pushed tag ${name}.` };
                      })
                    }
                    onAddRemote={(name, url) =>
                      git.run(async () => {
                        await access.gitRemoteAdd(name, url);
                        return { said: `Added remote ${name}.` };
                      })
                    }
                    onRenameRemote={(name, newName) =>
                      git.run(async () => {
                        await access.gitRemoteRename(name, newName);
                        return { said: `Renamed ${name} to ${newName}.` };
                      })
                    }
                    onRemoveRemote={(name) => preview({ kind: "removeRemote", name })}
                    onFetchRemote={(name) =>
                      git.run(async () => {
                        await access.gitFetch(name, true);
                        return { said: `Fetched ${name}.` };
                      })
                    }
                    onForcePush={(remote) =>
                      preview({
                        kind: "forcePush",
                        remote,
                        branch: state.branches.current,
                      })
                    }
                  />
                ) : tab === "bisect" ? (
                  <GitBisectAndWorktreesSection
                    bisect={state.bisect}
                    worktrees={state.worktrees}
                    busy={busy}
                    onPreview={preview}
                    onBisectMark={(verdict) =>
                      git.run(
                        async () => {
                          const next = await access.gitBisectMark(verdict);
                          return { said: next.message ?? `Marked the commit ${verdict}.` };
                        },
                        { changesFiles: true },
                      )
                    }
                    onBisectReset={() =>
                      git.run(
                        async () => {
                          await access.gitBisectReset();
                          return { said: "Ended the bisect." };
                        },
                        { changesFiles: true },
                      )
                    }
                  />
                ) : tab === "submodulesLfs" || tab === "lost" ? (
                  <GitSubmodulesLfsAndLostSection
                    mode={tab}
                    submodules={state.submodules}
                    lfs={state.lfs}
                    lostCommits={lostCommits}
                    busy={busy}
                    onUpdateSubmodules={() =>
                      git.run(async () => ({ said: await access.gitSubmodulesUpdate(true) }))
                    }
                    onLfsPull={() => git.run(async () => ({ said: await access.gitLfsPull() }))}
                    onLfsTrack={(pattern) =>
                      git.run(async () => ({
                        said: (await access.gitLfsTrack(pattern)) || `Tracking ${pattern}.`,
                      }))
                    }
                    onRecoverCommit={(sha, branchName) =>
                      git.run(async () => {
                        const result = await access.gitRecoverCommit(sha, branchName);
                        return { said: result.outcome ?? `Recovered ${sha.slice(0, 7)}.`, result };
                      })
                    }
                  />
                ) : (
                  <GitAmendAndRecoverySection
                    mode={tab}
                    points={state.points}
                    busy={busy}
                    onAmend={(message, stageAll) =>
                      git.ask({ preview: { kind: "amend", stageAll }, message })
                    }
                    onUndo={(point) => preview({ kind: "undo", id: point.id })}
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
      {git.dialog}
      <EditorRebaseDialog
        open={Boolean(rebasing)}
        initialOnto={rebasing?.onto ?? "main"}
        branch={rebasing?.branch}
        access={access}
        git={git}
        onClose={() => setRebasing(null)}
      />
    </>
  );
}
