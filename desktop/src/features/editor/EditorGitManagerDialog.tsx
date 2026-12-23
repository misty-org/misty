import { useCallback, useEffect, useState } from "react";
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
import { GitBranchesSection, type PendingPreviewAction } from "./GitBranchesSection";
import {
  GitAmendAndRecoverySection,
  GitStashesSection,
  GitTagsAndRemotesSection,
} from "./GitExtrasSections";
import { GitActionPreviewDialog } from "./GitActionPreviewDialog";
import type {
  ProjectAccessClient,
  ProjectGitBranchesSnapshot,
  ProjectGitMutationResult,
  ProjectGitRecoveryPoint,
  ProjectGitRemoteInfo,
  ProjectGitStashEntry,
  ProjectGitTagInfo,
} from "./project_access";

export type GitManagerTab = "branches" | "stashes" | "tags" | "remotes" | "amend" | "recovery";

/**
 * Full Git management dialog for Editor: branches (create, switch, merge, rename, delete),
 * stashes, tags, remotes, amend, safe force push, and recovery point Undo.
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
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [branches, setBranches] = useState<ProjectGitBranchesSnapshot | null>(null);
  const [stashes, setStashes] = useState<ProjectGitStashEntry[]>([]);
  const [tags, setTags] = useState<ProjectGitTagInfo[]>([]);
  const [remotes, setRemotes] = useState<ProjectGitRemoteInfo[]>([]);
  const [points, setPoints] = useState<ProjectGitRecoveryPoint[]>([]);
  const [pendingAction, setPendingAction] = useState<PendingPreviewAction | null>(null);

  useEffect(() => {
    if (open) setTab(initialTab);
  }, [initialTab, open]);

  const loadAll = useCallback(async () => {
    setLoading(true);
    try {
      const [br, st, tg, rm, pt] = await Promise.all([
        access.gitBranches(),
        access.gitStashList(),
        access.gitTagsList(),
        access.gitRemotesList(),
        access.gitRecoveryList(),
      ]);
      setBranches(br);
      setStashes(st);
      setTags(tg);
      setRemotes(rm);
      setPoints(pt);
    } catch (err) {
      notify({ tone: "error", message: err instanceof Error ? err.message : String(err) });
    } finally {
      setLoading(false);
    }
  }, [access]);

  useEffect(() => {
    if (open) void loadAll();
  }, [loadAll, open]);

  const undoPoint = useCallback(
    async (point: ProjectGitRecoveryPoint) => {
      setBusy(true);
      try {
        await access.gitRecoveryUndo(point.id);
        checkoutChanged(root);
        await loadAll();
        notify({ message: `Undid “${point.action}”.` });
      } catch (err) {
        notify({ tone: "error", message: err instanceof Error ? err.message : String(err) });
      } finally {
        setBusy(false);
      }
    },
    [access, loadAll, root],
  );

  const announceMutation = useCallback(
    (message: string, result?: ProjectGitMutationResult) => {
      const point = result?.recoveryPoint;
      notify({
        message,
        action: point
          ? { label: "Undo", onSelect: () => void undoPoint(point) }
          : undefined,
      });
    },
    [undoPoint],
  );

  const runAction = async (work: () => Promise<void>) => {
    setBusy(true);
    try {
      await work();
      checkoutChanged(root);
      await loadAll();
    } catch (err) {
      notify({ tone: "error", message: err instanceof Error ? err.message : String(err) });
    } finally {
      setBusy(false);
    }
  };

  const openPreview = (req: PendingPreviewAction) => {
    const wrapped: PendingPreviewAction = {
      ...req,
      execute: async () => {
        const p = req.preview;
        if (p.kind === "merge") {
          const res = await access.gitMerge(p.source, { squash: p.squash });
          if (res.outcome === "conflicts") {
            announceMutation(
              `Merge paused with conflicts in ${res.conflictedFiles.length} file${res.conflictedFiles.length === 1 ? "" : "s"}.`,
              res,
            );
          } else {
            announceMutation(`Merged ${p.source}.`, res);
          }
        } else if (p.kind === "deleteBranch") {
          const res = await access.gitBranchDelete(p.name, p.force);
          announceMutation(`Deleted branch ${p.name}.`, res);
        } else if (p.kind === "renameBranch") {
          const res = await access.gitBranchRename(p.oldName, p.newName);
          announceMutation(`Renamed ${p.oldName} to ${p.newName}.`, res);
        } else if (p.kind === "deleteTag") {
          const res = await access.gitTagDelete(p.name);
          announceMutation(`Deleted tag ${p.name}.`, res);
        } else if (p.kind === "dropStash") {
          const res = await access.gitStashDrop(p.index);
          announceMutation(`Dropped stash@{${p.index}}.`, res);
        } else if (p.kind === "forcePush") {
          const res = await access.gitPushSafe({
            remote: p.remote,
            branch: p.branch,
            forceWithLease: true,
          });
          announceMutation("Safe force push completed.", res);
        } else {
          await req.execute();
        }
      },
    };
    setPendingAction(wrapped);
  };

  return (
    <>
      <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
        <DialogContent className="max-w-2xl">
          <DialogHeader>
            <DialogTitle>Git repository tools</DialogTitle>
          </DialogHeader>
          <DialogBody className="flex flex-col gap-3">
            <ChoiceGroup
              label="Git sections"
              value={tab}
              onChange={(v) => setTab(v as GitManagerTab)}
              options={[
                { value: "branches", label: "Branches" },
                { value: "stashes", label: "Stashes" },
                { value: "tags", label: "Tags" },
                { value: "remotes", label: "Remotes" },
                { value: "amend", label: "Amend" },
                { value: "recovery", label: "Undo history" },
              ]}
            />
            {loading && !branches ? (
              <PaneLoading inline label="Read repository state" />
            ) : (
              <div className="misty-scrollbar max-h-96 overflow-y-auto pr-1">
                {tab === "branches" ? (
                  <GitBranchesSection
                    snapshot={branches}
                    busy={busy}
                    initialStartPoint={initialRef}
                    onCreate={(name, start, co) =>
                      runAction(async () => {
                        await access.gitBranchCreate(name, start || null, co);
                        notify({ message: `Created branch ${name}.` });
                      })
                    }
                    onSwitch={(name) =>
                      runAction(async () => {
                        await access.gitSwitchBranch(name, false);
                        notify({ message: `Switched to ${name}.` });
                      })
                    }
                    onRequestPreview={openPreview}
                  />
                ) : tab === "stashes" ? (
                  <GitStashesSection
                    stashes={stashes}
                    busy={busy}
                    onSave={(msg, untracked) =>
                      runAction(async () => {
                        await access.gitStashSave(msg || null, untracked);
                        notify({ message: "Saved changes to stash." });
                      })
                    }
                    onApply={(index, pop) =>
                      runAction(async () => {
                        const res = await access.gitStashApply(index, pop);
                        announceMutation(
                          pop ? `Popped stash@{${index}}.` : `Applied stash@{${index}}.`,
                          res,
                        );
                      })
                    }
                    onDrop={(index) =>
                      openPreview({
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
                    tags={tags}
                    remotes={remotes}
                    busy={busy}
                    initialTagTarget={initialRef}
                    onCreateTag={(name, target, msg) =>
                      runAction(async () => {
                        await access.gitTagCreate(name, target || null, msg || null);
                        notify({ message: `Created tag ${name}.` });
                      })
                    }
                    onDeleteTag={(name) =>
                      openPreview({
                        preview: { kind: "deleteTag", name },
                        confirmLabel: "Delete tag",
                        danger: true,
                        execute: async () => undefined,
                      })
                    }
                    onAddRemote={(name, url) =>
                      runAction(async () => {
                        await access.gitRemoteAdd(name, url);
                        notify({ message: `Added remote ${name}.` });
                      })
                    }
                    onRemoveRemote={(name) =>
                      runAction(async () => {
                        await access.gitRemoteRemove(name);
                        notify({ message: `Removed remote ${name}.` });
                      })
                    }
                    onFetchRemote={(name) =>
                      runAction(async () => {
                        await access.gitFetch(name, true);
                        notify({ message: `Fetched ${name}.` });
                      })
                    }
                    onForcePush={(remote) =>
                      openPreview({
                        preview: { kind: "forcePush", remote, branch: branches?.current ?? null },
                        confirmLabel: "Safe force push",
                        danger: true,
                        execute: async () => undefined,
                      })
                    }
                  />
                ) : (
                  <GitAmendAndRecoverySection
                    mode={tab}
                    points={points}
                    busy={busy}
                    onAmend={(msg, stageAll) =>
                      setPendingAction({
                        preview: { kind: "amend", stageAll },
                        confirmLabel: "Amend commit",
                        execute: async () => {
                          const res = await access.gitCommitAmend(msg || null, stageAll);
                          announceMutation("Amended last commit.", res);
                        },
                      })
                    }
                    onUndo={undoPoint}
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
        open={Boolean(pendingAction)}
        access={access}
        request={pendingAction?.preview ?? null}
        confirmLabel={pendingAction?.confirmLabel ?? "Continue"}
        danger={pendingAction?.danger}
        busy={busy}
        onClose={() => setPendingAction(null)}
        onConfirm={() => {
          const action = pendingAction;
          if (!action) return;
          void runAction(async () => {
            await action.execute();
            setPendingAction(null);
          });
        }}
      />
    </>
  );
}
