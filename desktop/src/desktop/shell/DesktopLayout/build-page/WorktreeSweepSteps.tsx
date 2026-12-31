import { RefreshCw } from "lucide-react";
import {
  Badge,
  Button,
  Checkbox,
  CodeBlock,
  EmptyState,
  FieldError,
  IconButton,
  OverflowFadeText,
  PaneLoading,
  Pressable,
  Progress,
  RowGroup,
  RowGroupSection,
  RowItem,
  Text,
  Tooltip,
  type ItemTone,
} from "@misty-ui/desktop";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import type { RepoWorktreeGroup, WorktreeItemView } from "./worktreeInventory";

export interface SweepRunRow {
  item: WorktreeItemView;
  status: "queued" | "working" | "done" | "kept" | "failed" | "settle-failed";
  reason?: string;
  output?: string;
}

export function worktreeBadgeTone(item: WorktreeItemView): ItemTone {
  switch (item.statusKind) {
    case "landed":
    case "at-base":
    case "clean":
      return "green";
    case "in-use":
      return "blue";
    case "stale":
      return "red";
    default:
      return "amber";
  }
}

export function prChipTone(state: "open" | "merged" | "closed"): ItemTone {
  if (state === "merged") return "violet";
  if (state === "open") return "green";
  return "red";
}

export function SweepSelectStep({
  loading,
  groups,
  allItemsCount,
  selectedIds,
  onToggleItem,
  onSelectSafe,
  onSelectAll,
  onRefresh,
}: {
  loading: boolean;
  groups: readonly RepoWorktreeGroup[];
  allItemsCount: number;
  selectedIds: ReadonlySet<string>;
  onToggleItem(id: string, checked: boolean): void;
  onSelectSafe(): void;
  onSelectAll(): void;
  onRefresh(): void;
}) {
  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center justify-between gap-2">
        <Text size="meta" tone="muted" wrap>
          Clean, landed, and base-commit worktrees are preselected. Conversations stay intact.
        </Text>
        <div className="flex shrink-0 items-center gap-1">
          <Button variant="quiet" size="sm" disabled={loading} onClick={onSelectSafe}>
            Safe only
          </Button>
          <Button variant="quiet" size="sm" disabled={loading} onClick={onSelectAll}>
            Select all
          </Button>
          <IconButton label="Refresh worktrees" disabled={loading} onClick={onRefresh}>
            <RefreshCw />
          </IconButton>
        </div>
      </div>
      {loading ? (
        <PaneLoading inline label="Worktrees" />
      ) : allItemsCount === 0 ? (
        <EmptyState
          inline
          title="No worktrees to sweep"
          line="No linked worktrees were found for the selected repositories."
          explain
        />
      ) : (
        <div className="flex flex-col gap-4">
          {groups.map((group) =>
            group.items.length === 0 && !group.error ? null : (
              <RowGroupSection
                key={group.repo.id}
                title={group.repo.name}
                count={group.items.length}
              >
                {group.error ? (
                  <div className="px-2 py-1.5">
                    <FieldError message={group.error} />
                  </div>
                ) : (
                  group.items.map((item) => (
                    <RowItem key={item.id} multiline hover="row">
                      <Checkbox
                        checked={selectedIds.has(item.id)}
                        disabled={item.raw.isProjectRoot}
                        aria-label={`Select ${item.raw.branch ?? item.raw.name}`}
                        onCheckedChange={(val) => onToggleItem(item.id, val === true)}
                      />
                      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                        <div className="flex min-w-0 items-center gap-2">
                          <Text as="span" size="control" className="min-w-0">
                            <OverflowFadeText>
                              {item.raw.branch ??
                                (item.raw.detached ? "Detached HEAD" : item.raw.name)}
                            </OverflowFadeText>
                          </Text>
                          <Tooltip content={item.statusReason}>
                            <Badge tone={worktreeBadgeTone(item)}>{item.statusLabel}</Badge>
                          </Tooltip>
                          {item.pr ? (
                            <Pressable
                              type="button"
                              aria-label={`Open pull request #${item.pr.number}`}
                              onClick={() => void openExternalLink(item.pr!.url)}
                            >
                              <Badge tone={prChipTone(item.pr.state)}>
                                #{item.pr.number} {item.pr.state}
                              </Badge>
                            </Pressable>
                          ) : null}
                        </div>
                        <Text size="caption" tone="muted" wrap>
                          {item.unsafeReasons.length > 0
                            ? item.unsafeReasons.join(", ")
                            : item.statusReason}
                        </Text>
                        {item.owners.length > 0 ? (
                          <Text size="micro" tone="muted" wrap>
                            Used by {item.owners.map((o) => o.title).join(", ")}
                          </Text>
                        ) : null}
                      </div>
                    </RowItem>
                  ))
                )}
              </RowGroupSection>
            ),
          )}
        </div>
      )}
    </div>
  );
}

export function SweepReviewStep({
  selectedItems,
  unsafeSelected,
  untrustedScripts,
  trustUntrusted,
  onTrustChange,
}: {
  selectedItems: readonly WorktreeItemView[];
  unsafeSelected: readonly WorktreeItemView[];
  untrustedScripts: readonly WorktreeItemView["raw"]["settle"][];
  trustUntrusted: boolean;
  onTrustChange(next: boolean): void;
}) {
  return (
    <div className="flex flex-col gap-3">
      <Text size="meta" tone="muted" wrap>
        Misty re-checks every worktree right before removing it. Committed work remains on its Git
        branch, but uncommitted and ignored files in removed folders are deleted.
      </Text>
      {unsafeSelected.length > 0 ? (
        <FieldError
          message={`${unsafeSelected.length} selected ${unsafeSelected.length === 1 ? "worktree has" : "worktrees have"} unsaved, unmerged, or active work.`}
        />
      ) : null}
      <RowGroup>
        {selectedItems.map((item) => (
          <RowItem key={item.id} multiline>
            <div className="flex min-w-0 flex-1 flex-col gap-0.5">
              <div className="flex min-w-0 items-center gap-2">
                <Text as="span" size="control" className="min-w-0">
                  <OverflowFadeText>
                    {item.repoName} / {item.raw.branch ?? item.raw.name}
                  </OverflowFadeText>
                </Text>
                <Badge tone={worktreeBadgeTone(item)}>{item.statusLabel}</Badge>
              </div>
              <Text size="caption" tone="muted" wrap>
                {item.raw.path}
              </Text>
              {item.unsafeReasons.length > 0 ? (
                <Text size="caption" tone="danger" wrap>
                  {item.unsafeReasons.join(", ")}
                </Text>
              ) : null}
            </div>
          </RowItem>
        ))}
      </RowGroup>
      {untrustedScripts.length > 0 ? (
        <div className="flex flex-col gap-2">
          <Text size="meta" wrap>
            Untrusted cleanup scripts found in selected repositories:
          </Text>
          {untrustedScripts.map((script) => (
            <div key={script.sha256} className="flex flex-col gap-1">
              <Text size="caption" tone="muted" wrap>
                {script.sourceFile} (SHA-256: {script.sha256?.slice(0, 16)}…)
              </Text>
              {script.command ? <CodeBlock code={script.command} wrap copy={false} /> : null}
            </div>
          ))}
          <label className="flex cursor-pointer items-center gap-2">
            <Checkbox
              checked={trustUntrusted}
              onCheckedChange={(val) => onTrustChange(val === true)}
            />
            <Text size="meta" wrap>
              Trust and run these cleanup scripts before removal (otherwise skip them)
            </Text>
          </label>
        </div>
      ) : null}
    </div>
  );
}

export function SweepRunningStep({
  running,
  runRows,
  completedCount,
}: {
  running: boolean;
  runRows: readonly SweepRunRow[];
  completedCount: number;
}) {
  return (
    <div className="flex flex-col gap-3">
      {running ? (
        <Progress
          value={runRows.length ? Math.round((completedCount / runRows.length) * 100) : 0}
        />
      ) : null}
      <RowGroup>
        {runRows.map((row) => (
          <RowItem key={row.item.id} multiline>
            <div className="flex min-w-0 flex-1 flex-col gap-1">
              <div className="flex items-center justify-between gap-2">
                <Text as="span" size="control" className="min-w-0">
                  <OverflowFadeText>
                    {row.item.repoName} / {row.item.raw.branch ?? row.item.raw.name}
                  </OverflowFadeText>
                </Text>
                <Badge
                  tone={
                    row.status === "done"
                      ? "green"
                      : row.status === "failed" || row.status === "settle-failed"
                        ? "red"
                        : row.status === "kept"
                          ? "amber"
                          : "blue"
                  }
                >
                  {row.status === "done"
                    ? "Removed"
                    : row.status === "kept"
                      ? "Kept"
                      : row.status === "settle-failed"
                        ? "Script failed"
                        : row.status === "failed"
                          ? "Failed"
                          : row.status === "working"
                            ? "In progress"
                            : "Queued"}
                </Badge>
              </div>
              {row.reason ? (
                <Text size="caption" tone="muted" wrap>
                  {row.reason}
                </Text>
              ) : null}
              {row.output ? <CodeBlock code={row.output} wrap copy={false} /> : null}
            </div>
          </RowItem>
        ))}
      </RowGroup>
    </div>
  );
}
