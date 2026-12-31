import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@misty-ui/desktop";
import { useBuildThreads } from "./buildThreads";
import { useRepositoryRegistry } from "./repositoryRegistry";
import { useWorkspaceCatalog } from "./workspaces/catalog";
import { useWorkspaceFolders } from "./workspaces/workspaceFolder";
import {
  inspectWorktreeInventory,
  sweepRemoveWorktreeItem,
  type RepoWorktreeGroup,
  type WorktreeItemView,
} from "./worktreeInventory";
import { trustWorktreeSettle } from "./worktreeSettle";
import {
  SweepReviewStep,
  SweepRunningStep,
  SweepSelectStep,
  type SweepRunRow,
} from "./WorktreeSweepSteps";
import { failureText } from "./worktrees";

type Step = "select" | "review" | "running";

export function WorktreeSweepDialog({
  open,
  account,
  scope,
  repoPath,
  onClose,
  onCompleted,
}: {
  open: boolean;
  account: string;
  scope: string;
  repoPath?: string;
  onClose(): void;
  onCompleted?(): void;
}) {
  const repos = useRepositoryRegistry(scope);
  const buildThreads = useBuildThreads(scope);
  const { items: workspaces } = useWorkspaceCatalog(scope);
  const workspaceFolders = useWorkspaceFolders(scope);

  const [step, setStep] = useState<Step>("select");
  const [loading, setLoading] = useState(false);
  const [groups, setGroups] = useState<RepoWorktreeGroup[]>([]);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(() => new Set());
  const [trustUntrusted, setTrustUntrusted] = useState(false);
  const [runRows, setRunRows] = useState<SweepRunRow[]>([]);
  const [running, setRunning] = useState(false);
  const cancelledRef = useRef(false);

  const inspect = useCallback(async () => {
    if (!open || !account) return;
    setLoading(true);
    try {
      const result = await inspectWorktreeInventory({
        account,
        scope,
        repos,
        buildThreads,
        workspaces,
        workspaceFolders,
        repoPathFilter: repoPath,
      });
      setGroups(result);
      const safe = new Set<string>();
      for (const group of result) {
        for (const item of group.items) {
          if (item.safeToSweep) safe.add(item.id);
        }
      }
      setSelectedIds(safe);
    } finally {
      setLoading(false);
    }
  }, [account, buildThreads, open, repoPath, repos, scope, workspaceFolders, workspaces]);

  useEffect(() => {
    if (!open) return;
    setStep("select");
    setRunRows([]);
    setRunning(false);
    setTrustUntrusted(false);
    cancelledRef.current = false;
    void inspect();
  }, [open, inspect]);

  const allItems = useMemo(() => groups.flatMap((g) => g.items), [groups]);
  const selectedItems = useMemo(
    () => allItems.filter((item) => selectedIds.has(item.id)),
    [allItems, selectedIds],
  );
  const unsafeSelected = useMemo(
    () => selectedItems.filter((item) => !item.safeToSweep),
    [selectedItems],
  );
  const untrustedScripts = useMemo(() => {
    const seen = new Map<string, WorktreeItemView["raw"]["settle"]>();
    for (const item of selectedItems) {
      const s = item.raw.settle;
      if (s.hasSettle && !s.trusted && s.sha256 && s.configRoot) {
        seen.set(`${s.configRoot}:${s.sha256}`, s);
      }
    }
    return [...seen.values()];
  }, [selectedItems]);

  const toggleItem = (id: string, checked: boolean) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (checked) next.add(id);
      else next.delete(id);
      return next;
    });
  };

  const executeSweep = async (targets: WorktreeItemView[], forceSettleSkip = false) => {
    cancelledRef.current = false;
    setStep("running");
    setRunning(true);
    const initial: SweepRunRow[] = targets.map((item) => ({ item, status: "queued" }));
    setRunRows(initial);

    if (trustUntrusted && !forceSettleSkip) {
      for (const script of untrustedScripts) {
        if (script.configRoot && script.sourceFile && script.sha256) {
          await trustWorktreeSettle(
            scope,
            script.configRoot,
            script.configRoot,
            script.sourceFile,
            script.sha256,
          ).catch(() => undefined);
        }
      }
    }

    const rows = [...initial];
    const publish = () => setRunRows([...rows]);

    for (let i = 0; i < rows.length; i++) {
      if (cancelledRef.current) break;
      const entry = rows[i]!;
      entry.status = "working";
      publish();

      const allowUnsafe = !entry.item.safeToSweep;
      const forceDirty =
        allowUnsafe && (entry.item.raw.changed > 0 || entry.item.raw.untracked > 0);
      const skipSettle =
        forceSettleSkip ||
        (entry.item.raw.settle.hasSettle && !entry.item.raw.settle.trusted && !trustUntrusted);

      try {
        const outcome = await sweepRemoveWorktreeItem({
          account,
          scope,
          item: entry.item,
          buildThreads,
          allowUnsafe,
          forceDirty,
          skipSettle,
          allowSettleFailure: forceSettleSkip,
        });
        if (outcome.status === "done") {
          entry.status = "done";
          entry.reason = outcome.settleWarning ?? undefined;
        } else if (outcome.status === "kept") {
          entry.status = "kept";
          entry.reason = outcome.reason;
        } else if (outcome.status === "needsTrust") {
          entry.status = "kept";
          entry.reason = `Cleanup script in ${outcome.file} is not trusted.`;
        } else if (outcome.status === "settleFailed") {
          entry.status = "settle-failed";
          entry.reason = outcome.error;
          entry.output = [outcome.stdout.trim(), outcome.stderr.trim()].filter(Boolean).join("\n");
        } else {
          entry.status = "kept";
          entry.reason = "Cancelled.";
        }
      } catch (cause) {
        entry.status = "failed";
        entry.reason = failureText(cause);
      }
      publish();
    }

    setRunning(false);
    onCompleted?.();
  };

  const completedCount = runRows.filter(
    (r) => r.status !== "queued" && r.status !== "working",
  ).length;
  const settleFailures = runRows.filter((r) => r.status === "settle-failed");
  const singleRepoName = repoPath
    ? (repos.find((r) => r.path === repoPath)?.name ?? "repository")
    : undefined;

  return (
    <Dialog open={open} onOpenChange={(next) => !next && !running && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>
            {step === "review"
              ? "Review sweep"
              : step === "running"
                ? "Sweep results"
                : singleRepoName
                  ? `Sweep worktrees in ${singleRepoName}`
                  : "Sweep worktrees"}
          </DialogTitle>
        </DialogHeader>
        <DialogBody>
          {step === "select" ? (
            <SweepSelectStep
              loading={loading}
              groups={groups}
              allItemsCount={allItems.length}
              selectedIds={selectedIds}
              onToggleItem={toggleItem}
              onSelectSafe={() =>
                setSelectedIds(
                  new Set(allItems.filter((item) => item.safeToSweep).map((item) => item.id)),
                )
              }
              onSelectAll={() =>
                setSelectedIds(
                  new Set(
                    allItems.filter((item) => !item.raw.isProjectRoot).map((item) => item.id),
                  ),
                )
              }
              onRefresh={() => void inspect()}
            />
          ) : null}
          {step === "review" ? (
            <SweepReviewStep
              selectedItems={selectedItems}
              unsafeSelected={unsafeSelected}
              untrustedScripts={untrustedScripts}
              trustUntrusted={trustUntrusted}
              onTrustChange={setTrustUntrusted}
            />
          ) : null}
          {step === "running" ? (
            <SweepRunningStep running={running} runRows={runRows} completedCount={completedCount} />
          ) : null}
        </DialogBody>
        <DialogFooter
          start={
            step === "running" && !running && settleFailures.length > 0 ? (
              <Button
                variant="danger"
                onClick={() =>
                  void executeSweep(
                    settleFailures.map((r) => r.item),
                    true,
                  )
                }
              >
                Remove failed anyway
              </Button>
            ) : undefined
          }
        >
          {step === "select" ? (
            <>
              <Button variant="secondary" onClick={onClose}>
                Cancel
              </Button>
              <Button
                variant="primary"
                disabled={loading || selectedItems.length === 0}
                onClick={() => setStep("review")}
              >
                Review ({selectedItems.length})
              </Button>
            </>
          ) : null}
          {step === "review" ? (
            <>
              <Button variant="secondary" onClick={() => setStep("select")}>
                Back
              </Button>
              <Button variant="secondary" onClick={onClose}>
                Cancel
              </Button>
              <Button
                variant="danger"
                disabled={selectedItems.length === 0}
                onClick={() => void executeSweep(selectedItems)}
              >
                Remove
              </Button>
            </>
          ) : null}
          {step === "running" ? (
            running ? (
              <Button
                variant="secondary"
                onClick={() => {
                  cancelledRef.current = true;
                }}
              >
                Stop
              </Button>
            ) : (
              <Button variant="primary" onClick={onClose}>
                Done
              </Button>
            )
          ) : null}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
