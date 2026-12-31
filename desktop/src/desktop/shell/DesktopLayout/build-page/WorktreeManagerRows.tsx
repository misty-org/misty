import { Copy, FolderOpen, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  Checkbox,
  CodeBlock,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  FoldChevron,
  MenuItem,
  OverflowFadeText,
  PaneLoading,
  Pressable,
  RowActions,
  RowGroup,
  RowItem,
  RowTools,
  Text,
  Tooltip,
  notify,
} from "@misty-ui/desktop";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import { buildThreadPath } from "./buildThreads";
import { workspaceThreadPath } from "./workspaces/workspaceThread";
import type { RepoWorktreeGroup, WorktreeItemView } from "./worktreeInventory";
import { prChipTone, worktreeBadgeTone } from "./WorktreeSweepSteps";
import { failureText, revealWorktree } from "./worktrees";

function formatAge(timestamp: number): string {
  if (!timestamp) return "Activity unknown";
  const days = Math.floor(Math.max(0, Date.now() - timestamp) / 86_400_000);
  if (days === 0) return "Active today";
  if (days === 1) return "Active yesterday";
  return `${days}d ago`;
}

export function WorktreeRepoSection({
  account,
  scope,
  group,
  collapsed,
  selectedIds,
  onToggleCollapse,
  onToggleSelect,
  onOpenResource,
  onDeleteItem,
}: {
  account: string;
  scope: string;
  group: RepoWorktreeGroup;
  collapsed: boolean;
  selectedIds: ReadonlySet<string>;
  onToggleCollapse(): void;
  onToggleSelect(id: string, checked: boolean): void;
  onOpenResource?: (path: string) => void;
  onDeleteItem(item: WorktreeItemView): void;
}) {
  return (
    <section className="flex flex-col gap-1.5">
      <Pressable
        type="button"
        wash="text"
        aria-expanded={!collapsed}
        onClick={onToggleCollapse}
        className="flex items-center justify-between gap-2 px-1 py-0.5 text-left"
      >
        <div className="flex min-w-0 items-center gap-1.5">
          <FoldChevron open={!collapsed} />
          <Text as="span" size="meta" weight="medium" className="min-w-0">
            <OverflowFadeText>{group.repo.name}</OverflowFadeText>
          </Text>
        </div>
        <Text as="span" size="caption" tone="muted">
          {group.items.length}
        </Text>
      </Pressable>
      {!collapsed ? (
        <RowGroup>
          {group.error ? (
            <div className="px-2 py-1.5">
              <FieldError message={group.error} />
            </div>
          ) : (
            group.items.map((item) => {
              const primaryOwner = item.owners[0];
              return (
                <RowItem key={item.id} multiline hover="row">
                  <Checkbox
                    checked={selectedIds.has(item.id)}
                    disabled={item.raw.isProjectRoot}
                    aria-label={`Select ${item.raw.branch ?? item.raw.name}`}
                    onCheckedChange={(val) => onToggleSelect(item.id, val === true)}
                  />
                  <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                    <div className="flex min-w-0 items-center gap-2">
                      <Text as="span" size="control" className="min-w-0">
                        <OverflowFadeText>
                          {item.raw.branch ?? (item.raw.detached ? "Detached HEAD" : item.raw.name)}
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
                    <Text as="span" size="caption" tone="muted" className="min-w-0">
                      <OverflowFadeText>
                        {primaryOwner
                          ? `${primaryOwner.title}, ${formatAge(item.lastActivityAt)}`
                          : `${item.raw.path}, ${formatAge(item.lastActivityAt)}`}
                      </OverflowFadeText>
                    </Text>
                  </div>
                  <RowTools reveal="hover">
                    <RowActions label={`${item.raw.branch ?? item.raw.name} actions`} width="sm">
                      {primaryOwner && onOpenResource ? (
                        <MenuItem
                          label="Open thread"
                          onSelect={() =>
                            onOpenResource(
                              primaryOwner.kind === "thread"
                                ? buildThreadPath(primaryOwner.id)
                                : (workspaceThreadPath(scope, primaryOwner.id) ?? "/build"),
                            )
                          }
                        />
                      ) : null}
                      {item.raw.exists ? (
                        <MenuItem
                          icon={FolderOpen}
                          label="Show in folder"
                          onSelect={() =>
                            void revealWorktree(account, item.raw.path).catch((err) =>
                              notify({ tone: "error", message: failureText(err) }),
                            )
                          }
                        />
                      ) : null}
                      <MenuItem
                        icon={Copy}
                        label="Copy path"
                        onSelect={() => {
                          void navigator.clipboard?.writeText(item.raw.path);
                          notify({ tone: "neutral", message: "Worktree path copied." });
                        }}
                      />
                      <MenuItem
                        icon={Trash2}
                        label="Delete worktree"
                        danger
                        onSelect={() => onDeleteItem(item)}
                      />
                    </RowActions>
                  </RowTools>
                </RowItem>
              );
            })
          )}
        </RowGroup>
      ) : null}
    </section>
  );
}

export function WorktreeDeleteConfirmDialog({
  targets,
  deleting,
  error,
  onClose,
  onDelete,
  onRemoveAnyway,
}: {
  targets: readonly WorktreeItemView[] | null;
  deleting: boolean;
  error: { message: string; output?: string; settleFailed?: boolean } | null;
  onClose(): void;
  onDelete(): void;
  onRemoveAnyway(): void;
}) {
  return (
    <Dialog open={Boolean(targets)} onOpenChange={(next) => !next && !deleting && onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>
            {targets && targets.length > 1
              ? `Delete ${targets.length} worktrees?`
              : "Delete worktree?"}
          </DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-3">
            <Text size="meta" tone="muted" wrap>
              Removes the worktree folder and runs any trusted cleanup script first (60 s limit).
              Committed work stays on its branch, but uncommitted and ignored files are deleted.
            </Text>
            {targets?.some((t) => !t.safeToSweep) ? (
              <FieldError message="Selection includes uncommitted, unmerged, or active work." />
            ) : null}
            {deleting ? <PaneLoading inline label="Worktree removal" /> : null}
            {error ? (
              <div className="flex flex-col gap-2">
                <FieldError message={error.message} />
                {error.output ? <CodeBlock code={error.output} wrap copy={false} /> : null}
              </div>
            ) : null}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" disabled={deleting} onClick={onClose}>
            Cancel
          </Button>
          {error?.settleFailed ? (
            <Button variant="danger" disabled={deleting} onClick={onRemoveAnyway}>
              Remove anyway
            </Button>
          ) : (
            <Button variant="danger" disabled={deleting} onClick={onDelete}>
              Delete
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
