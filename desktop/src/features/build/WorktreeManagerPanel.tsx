import { useCallback, useEffect, useMemo, useState } from "react";
import { Bot, ChevronsDownUp, ChevronsUpDown, Paintbrush, RefreshCw } from "lucide-react";
import {
  Button,
  CollectionFilterMenu,
  EmptyState,
  IconButton,
  PaneLoading,
  SearchField,
  Text,
  notify,
  type CollectionFilterGroup,
} from "@misty-ui/desktop";
import { useBuildThreads } from "./buildThreads";
import { useRepositoryRegistry } from "./repositoryRegistry";
import { ScriptTrustDialog, type ScriptTrustPrompt } from "./ScriptTrustDialog";
import { useWorkspaceCatalog } from "./workspaces/catalog";
import { useWorkspaceFolders } from "./workspaces/workspaceFolder";
import {
  inspectWorktreeInventory,
  sweepRemoveWorktreeItem,
  type RepoWorktreeGroup,
  type WorktreeItemView,
} from "./worktreeInventory";
import { WorktreeDeleteConfirmDialog, WorktreeRepoSection } from "./WorktreeManagerRows";
import { trustWorktreeSettle } from "./worktreeSettle";
import { WorktreeSweepDialog } from "./WorktreeSweepDialog";
import { failureText } from "./worktrees";
import { WORKFLOW_SKILL_MAP } from "@misty/agent-kit/composer/workflowSkills";
import { commentDraftPort } from "@shared/lib/commentDraftPort";

type StatusFilter = "all" | "clean" | "dirty" | "merged" | "stale" | "in-use";
type SortOrder = "newest" | "oldest" | "branch";

function matchesFilter(item: WorktreeItemView, filter: StatusFilter): boolean {
  switch (filter) {
    case "all":
      return true;
    case "clean":
      return (
        item.statusKind === "clean" || item.statusKind === "landed" || item.statusKind === "at-base"
      );
    case "dirty":
      return (
        item.statusKind === "dirty" ||
        item.statusKind === "unpushed" ||
        item.statusKind === "review"
      );
    case "merged":
      return item.statusKind === "landed" || item.pr?.state === "merged";
    case "stale":
      return item.statusKind === "stale";
    case "in-use":
      return item.statusKind === "in-use";
  }
}

export function WorktreeManagerPanel({
  account,
  scope,
  spaceId,
  onOpenResource,
  onGroupsLoaded,
}: {
  account: string;
  scope: string;
  spaceId: string | null;
  onOpenResource?: (path: string) => void;
  onGroupsLoaded?: (groups: RepoWorktreeGroup[]) => void;
}) {
  const repos = useRepositoryRegistry(scope);
  const buildThreads = useBuildThreads(scope);
  const { items: workspaces } = useWorkspaceCatalog(scope);
  const workspaceFolders = useWorkspaceFolders(scope);

  const [groups, setGroups] = useState<RepoWorktreeGroup[]>([]);
  const [loading, setLoading] = useState(false);
  const [query, setQuery] = useState("");
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [sortOrder, setSortOrder] = useState<SortOrder>("newest");
  const [collapsed, setCollapsed] = useState<Set<string>>(() => new Set());
  const [selectedIds, setSelectedIds] = useState<Set<string>>(() => new Set());
  const [sweepOpen, setSweepOpen] = useState(false);
  const [confirmTargets, setConfirmTargets] = useState<WorktreeItemView[] | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<{
    message: string;
    output?: string;
    settleFailed?: boolean;
  } | null>(null);
  const [trustPrompt, setTrustPrompt] = useState<
    (ScriptTrustPrompt & { configRoot: string; targets: WorktreeItemView[] }) | null
  >(null);

  const refresh = useCallback(async () => {
    if (!account) return;
    setLoading(true);
    try {
      const next = await inspectWorktreeInventory({
        account,
        scope,
        repos,
        buildThreads,
        workspaces,
        workspaceFolders,
      });
      setGroups(next);
      onGroupsLoaded?.(next);
      const validIds = new Set(next.flatMap((g) => g.items.map((i) => i.id)));
      setSelectedIds((prev) => new Set([...prev].filter((id) => validIds.has(id))));
    } finally {
      setLoading(false);
    }
  }, [account, buildThreads, onGroupsLoaded, repos, scope, workspaceFolders, workspaces]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const filteredGroups = useMemo(() => {
    const q = query.trim().toLowerCase();
    return groups
      .map((group) => {
        const items = group.items
          .filter((item) => {
            if (!matchesFilter(item, statusFilter)) return false;
            if (!q) return true;
            const hay = [
              group.repo.name,
              item.raw.branch ?? "",
              item.raw.path,
              item.pr ? `#${item.pr.number} ${item.pr.title}` : "",
              ...item.owners.map((o) => o.title),
            ]
              .join(" ")
              .toLowerCase();
            return hay.includes(q);
          })
          .sort((a, b) => {
            if (sortOrder === "branch") {
              return (a.raw.branch ?? a.raw.name).localeCompare(b.raw.branch ?? b.raw.name);
            }
            if (sortOrder === "oldest") return a.lastActivityAt - b.lastActivityAt;
            return b.lastActivityAt - a.lastActivityAt;
          });
        return { ...group, items };
      })
      .filter((group) => group.items.length > 0 || (group.error && !q && statusFilter === "all"));
  }, [groups, query, sortOrder, statusFilter]);

  const visibleItems = useMemo(() => filteredGroups.flatMap((g) => g.items), [filteredGroups]);
  const selectedItems = useMemo(
    () => visibleItems.filter((item) => selectedIds.has(item.id)),
    [selectedIds, visibleItems],
  );
  const allCollapsed =
    filteredGroups.length > 0 && filteredGroups.every((g) => collapsed.has(g.repo.id));

  const filterGroups: CollectionFilterGroup[] = [
    {
      label: "Status",
      value: statusFilter,
      defaultValue: "all",
      onChange: (next) => setStatusFilter(next as StatusFilter),
      options: [
        { value: "all", label: "All worktrees" },
        { value: "clean", label: "Clean" },
        { value: "dirty", label: "Dirty or unpushed" },
        { value: "merged", label: "Merged" },
        { value: "stale", label: "Stale" },
        { value: "in-use", label: "In use" },
      ],
    },
    {
      label: "Sort",
      kind: "sort",
      value: sortOrder,
      defaultValue: "newest",
      onChange: (next) => setSortOrder(next as SortOrder),
      options: [
        { value: "newest", label: "Most recently active" },
        { value: "oldest", label: "Least recently active" },
        { value: "branch", label: "Branch name" },
      ],
    },
  ];

  const runDelete = async (
    targets: readonly WorktreeItemView[],
    options: { skipSettle?: boolean; allowSettleFailure?: boolean } = {},
  ) => {
    setDeleting(true);
    setDeleteError(null);
    let removed = 0;
    const problems: string[] = [];
    try {
      for (let i = 0; i < targets.length; i++) {
        const item = targets[i]!;
        const allowUnsafe = !item.safeToSweep;
        const forceDirty = allowUnsafe && (item.raw.changed > 0 || item.raw.untracked > 0);
        const outcome = await sweepRemoveWorktreeItem({
          account,
          scope,
          item,
          buildThreads,
          allowUnsafe,
          forceDirty,
          skipSettle: options.skipSettle,
          allowSettleFailure: options.allowSettleFailure,
        });
        if (outcome.status === "done") {
          removed += 1;
        } else if (outcome.status === "needsTrust") {
          setTrustPrompt({
            repoPath: outcome.configRoot,
            configRoot: outcome.configRoot,
            file: outcome.file,
            sha256: outcome.sha256,
            scriptName: "settle",
            command: outcome.command,
            targets: targets.slice(i),
          });
          setDeleting(false);
          return;
        } else if (outcome.status === "settleFailed") {
          const out = [outcome.stdout.trim(), outcome.stderr.trim()].filter(Boolean).join("\n");
          setDeleteError({ message: outcome.error, output: out, settleFailed: true });
          setDeleting(false);
          await refresh();
          return;
        } else if (outcome.status === "kept") {
          problems.push(`${item.raw.branch ?? item.raw.name}: ${outcome.reason}`);
        }
      }
      if (problems.length > 0) {
        setDeleteError({ message: problems.join("; ") });
      } else {
        setConfirmTargets(null);
        setSelectedIds(new Set());
        if (removed > 0) {
          notify({
            tone: "neutral",
            message: `Removed ${removed} ${removed === 1 ? "worktree" : "worktrees"}.`,
          });
        }
      }
      await refresh();
    } catch (cause) {
      setDeleteError({ message: failureText(cause) });
    } finally {
      setDeleting(false);
    }
  };

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center gap-2">
        <SearchField
          wide
          aria-label="Search worktrees"
          placeholder="Search repo, branch, path, PR, or thread"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onClear={() => setQuery("")}
        />
        <CollectionFilterMenu
          label="Filter worktrees"
          groups={filterGroups}
          active={statusFilter !== "all"}
          onReset={() => {
            setStatusFilter("all");
            setSortOrder("newest");
          }}
        />
        <IconButton
          label={allCollapsed ? "Expand all repositories" : "Collapse all repositories"}
          disabled={filteredGroups.length === 0}
          onClick={() =>
            setCollapsed(allCollapsed ? new Set() : new Set(filteredGroups.map((g) => g.repo.id)))
          }
        >
          {allCollapsed ? <ChevronsUpDown /> : <ChevronsDownUp />}
        </IconButton>
        <IconButton label="Refresh worktrees" disabled={loading} onClick={() => void refresh()}>
          <RefreshCw />
        </IconButton>
        <Button
          variant="secondary"
          icon={Bot}
          disabled={groups.length === 0}
          onClick={() => {
            const firstRepo = groups[0]?.repo.path ?? "";
            const inventory = groups
              .flatMap((g) =>
                g.items.map(
                  (item) =>
                    `- ${g.repo.name} | branch=${item.raw.branch ?? "detached"} | status=${item.statusKind} | path=${item.raw.path}${item.pr ? ` | PR #${item.pr.number} (${item.pr.state})` : ""}`,
                ),
              )
              .slice(0, 60)
              .join("\n");
            const prompt = WORKFLOW_SKILL_MAP["tidy-worktrees"]!.buildPrompt(
              `Audit these ${visibleItems.length} worktrees across Build threads and workspaces:\n${inventory}`,
              { spaceId, folderPath: firstRepo },
            );
            const port = commentDraftPort.maybe();
            if (port) {
              const targets = port.targets(spaceId ?? undefined);
              const target = targets.find((item) => item.kind === "new-thread") ?? targets[0];
              if (target) {
                void Promise.resolve(port.insertDraft(target.id, prompt, { navigate: true }))
                  .then(() => notify({ message: "Worktree audit draft opened in Build." }))
                  .catch((err) => notify({ tone: "error", message: failureText(err) }));
              } else {
                void navigator.clipboard?.writeText(prompt);
                notify({ message: "Worktree audit prompt copied to clipboard." });
              }
            } else {
              void navigator.clipboard?.writeText(prompt);
              notify({ message: "Worktree audit prompt copied to clipboard." });
            }
          }}
        >
          Audit with agent
        </Button>
        <Button variant="secondary" icon={Paintbrush} onClick={() => setSweepOpen(true)}>
          Sweep
        </Button>
      </div>

      {visibleItems.length > 0 ? (
        <div className="flex items-center justify-between gap-2">
          <Text size="caption" tone="muted">
            {selectedItems.length > 0
              ? `${selectedItems.length} selected of ${visibleItems.length} visible`
              : `${visibleItems.length} ${visibleItems.length === 1 ? "worktree" : "worktrees"}`}
          </Text>
          <div className="flex items-center gap-1.5">
            {selectedItems.length > 0 ? (
              <>
                <Button variant="quiet" size="sm" onClick={() => setSelectedIds(new Set())}>
                  Clear
                </Button>
                <Button
                  variant="danger"
                  size="sm"
                  onClick={() => {
                    setDeleteError(null);
                    setConfirmTargets(selectedItems);
                  }}
                >
                  Delete ({selectedItems.length})
                </Button>
              </>
            ) : (
              <Button
                variant="quiet"
                size="sm"
                onClick={() =>
                  setSelectedIds(
                    new Set(
                      visibleItems
                        .filter((item) => item.statusKind !== "in-use" && !item.raw.isProjectRoot)
                        .map((item) => item.id),
                    ),
                  )
                }
              >
                Select all
              </Button>
            )}
          </div>
        </div>
      ) : null}

      {loading && groups.length === 0 ? (
        <PaneLoading inline label="Worktrees" />
      ) : filteredGroups.length === 0 ? (
        <EmptyState
          inline
          title={query || statusFilter !== "all" ? "No matching worktrees" : "No worktrees yet"}
          line={
            query || statusFilter !== "all"
              ? "Try a different search or clear your filters."
              : "Worktrees created for Build threads or workspaces appear here."
          }
          explain
        />
      ) : (
        <div className="flex flex-col gap-3">
          {filteredGroups.map((group) => (
            <WorktreeRepoSection
              key={group.repo.id}
              account={account}
              scope={scope}
              group={group}
              collapsed={collapsed.has(group.repo.id)}
              selectedIds={selectedIds}
              onToggleCollapse={() =>
                setCollapsed((prev) => {
                  const next = new Set(prev);
                  if (next.has(group.repo.id)) next.delete(group.repo.id);
                  else next.add(group.repo.id);
                  return next;
                })
              }
              onToggleSelect={(id, checked) =>
                setSelectedIds((prev) => {
                  const next = new Set(prev);
                  if (checked) next.add(id);
                  else next.delete(id);
                  return next;
                })
              }
              onOpenResource={onOpenResource}
              onDeleteItem={(item) => {
                setDeleteError(null);
                setConfirmTargets([item]);
              }}
            />
          ))}
        </div>
      )}

      <WorktreeSweepDialog
        open={sweepOpen}
        account={account}
        scope={scope}
        onClose={() => setSweepOpen(false)}
        onCompleted={() => void refresh()}
      />

      <WorktreeDeleteConfirmDialog
        targets={confirmTargets}
        deleting={deleting}
        error={deleteError}
        onClose={() => setConfirmTargets(null)}
        onDelete={() => confirmTargets && void runDelete(confirmTargets)}
        onRemoveAnyway={() =>
          confirmTargets &&
          void runDelete(confirmTargets, { skipSettle: true, allowSettleFailure: true })
        }
      />

      <ScriptTrustDialog
        prompt={trustPrompt}
        busy={deleting}
        onCancel={() => setTrustPrompt(null)}
        onTrustAndRun={() => {
          if (!trustPrompt) return;
          const prompt = trustPrompt;
          setTrustPrompt(null);
          void trustWorktreeSettle(
            scope,
            prompt.configRoot,
            prompt.configRoot,
            prompt.file,
            prompt.sha256,
          )
            .then(() => runDelete(prompt.targets))
            .catch((err) => setDeleteError({ message: failureText(err) }));
        }}
      />
    </div>
  );
}
