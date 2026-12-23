import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Download,
  GitBranch,
  History,
  RefreshCw,
  Upload,
} from "lucide-react";
import {
  Button,
  ChoiceGroup,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  ErrorState,
  GitCommitGraph,
  IconButton,
  MenuItem,
  MenuTrigger,
  PaneLoading,
  SearchField,
  Separator,
  Text,
  notify,
  type CommitGraphEntry,
} from "@misty/ui";
import { relativeTime } from "@misty/work/git/forge_words";
import { checkoutChanged, useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import type { GitManagerTab } from "./EditorGitManagerDialog";
import { MissingGitBanner } from "./MissingGitBanner";
import type {
  ProjectAccessClient,
  ProjectGitAvailability,
  ProjectGitCommitSummary,
  ProjectGitRecoveryPoint,
} from "./project_access";

const PAGE_SIZE = 100;

/**
 * Editor History block: loads commit graph across all branches, remotes, and tags (with a toggle
 * for current branch only), opens commits as Pierre diffs in center tabs, exposes Fetch, Git
 * manager (branches, stashes, tags, remotes, amend, merge), Safe Force Push, and Recovery Undo.
 */
export function EditorHistoryBlock({
  access,
  root,
  selectedSha,
  onSelectCommit,
  onOpenGitManager,
  onRequestForcePush,
  onExplainCommit,
  onCreateBranchFromCommit,
  onCreateTagFromCommit,
}: {
  access: ProjectAccessClient;
  root: string;
  selectedSha?: string;
  onSelectCommit(commit: CommitGraphEntry): void;
  onOpenGitManager(initialTab?: GitManagerTab, initialRef?: string): void;
  onRequestForcePush(): void;
  onExplainCommit?(commit: CommitGraphEntry): void;
  onCreateBranchFromCommit?(sha: string): void;
  onCreateTagFromCommit?(sha: string): void;
}) {
  const [availability, setAvailability] = useState<ProjectGitAvailability | null>(null);
  const [scope, setScope] = useState<"all" | "head">("all");
  const [query, setQuery] = useState("");
  const [commits, setCommits] = useState<ProjectGitCommitSummary[]>([]);
  const [recoveryPoints, setRecoveryPoints] = useState<ProjectGitRecoveryPoint[]>([]);
  const [hasMore, setHasMore] = useState(false);
  const [loading, setLoading] = useState(true);
  const [fetching, setFetching] = useState(false);
  const [undoing, setUndoing] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(
    async (offset = 0, append = false) => {
      if (!append) setLoading(true);
      setError(null);
      try {
        const avail = await access.gitAvailability();
        setAvailability(avail);
        if (!avail.installed) {
          setCommits([]);
          setLoading(false);
          return;
        }
        const [page, points] = await Promise.all([
          access.gitCommits({ limit: PAGE_SIZE, offset, all: scope === "all" }),
          access.gitRecoveryList().catch(() => []),
        ]);
        setCommits((prev) => (append ? [...prev, ...page] : page));
        setHasMore(page.length === PAGE_SIZE);
        setRecoveryPoints(points);
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      } finally {
        setLoading(false);
      }
    },
    [access, scope],
  );

  useEffect(() => {
    void load(0, false);
  }, [load]);

  useCheckoutUpdates(root, useCallback(() => void load(0, false), [load]));

  const handleFetch = async () => {
    setFetching(true);
    try {
      await access.gitFetch(null, true);
      checkoutChanged(root);
      notify({ message: "Fetched all remotes." });
    } catch (err) {
      notify({ tone: "error", message: err instanceof Error ? err.message : String(err) });
    } finally {
      setFetching(false);
    }
  };

  const handleUndo = async (point: ProjectGitRecoveryPoint) => {
    setUndoing(true);
    try {
      await access.gitRecoveryUndo(point.id);
      checkoutChanged(root);
      notify({ message: `Undid “${point.action}”.` });
    } catch (err) {
      notify({ tone: "error", message: err instanceof Error ? err.message : String(err) });
    } finally {
      setUndoing(false);
    }
  };

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return commits;
    return commits.filter(
      (c) =>
        c.subject.toLowerCase().includes(needle) ||
        c.author.toLowerCase().includes(needle) ||
        c.shortSha.toLowerCase().includes(needle) ||
        c.decorations.toLowerCase().includes(needle),
    );
  }, [commits, query]);

  if (availability && !availability.installed) {
    return <MissingGitBanner availability={availability} onRetry={() => void load(0, false)} />;
  }

  return (
    <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <div className="flex shrink-0 items-center gap-1.5 px-2 py-1.5">
        <ChoiceGroup
          label="History scope"
          value={scope}
          onChange={(v) => setScope(v as "all" | "head")}
          options={[
            { value: "all", label: "All refs" },
            { value: "head", label: "Current" },
          ]}
        />
        <div className="min-w-0 flex-1">
          <SearchField
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filter commits"
            aria-label="Filter commits"
          />
        </div>
        <IconButton
          label="Fetch all remotes"
          disabled={fetching}
          onClick={() => void handleFetch()}
        >
          <Download />
        </IconButton>
        <IconButton
          label="Manage branches, stashes, tags, remotes, and amend"
          onClick={() => onOpenGitManager("branches")}
        >
          <GitBranch />
        </IconButton>
        <IconButton label="Safe force push (--force-with-lease)" onClick={onRequestForcePush}>
          <Upload />
        </IconButton>
        <DropdownMenu>
          <MenuTrigger
            iconOnly
            icon={History}
            label="Recovery points and Undo"
            disabled={undoing}
          />
          <DropdownMenuContent align="end">
            {recoveryPoints.length === 0 ? (
              <MenuItem label="No recovery points saved yet" disabled onSelect={() => undefined} />
            ) : (
              recoveryPoints.slice(0, 10).map((point) => (
                <MenuItem
                  key={point.id}
                  label={`Undo: ${point.action}`}
                  onSelect={() => void handleUndo(point)}
                />
              ))
            )}
            <MenuItem
              label="Recover lost commits (reflog & dangling)"
              onSelect={() => onOpenGitManager("lost")}
            />
            <MenuItem
              label="View all recovery points"
              onSelect={() => onOpenGitManager("recovery")}
            />
          </DropdownMenuContent>
        </DropdownMenu>
        <IconButton label="Refresh history" onClick={() => void load(0, false)}>
          <RefreshCw />
        </IconButton>
      </div>
      <Separator />
      <div className="misty-scrollbar flex min-h-0 flex-1 flex-col overflow-auto p-1.5">
        {loading && commits.length === 0 ? (
          <PaneLoading label="Read commit history" />
        ) : error ? (
          <ErrorState
            title="Couldn’t read commit history"
            line={error}
            action={{ label: "Try again", onClick: () => void load(0, false) }}
          />
        ) : filtered.length === 0 ? (
          <EmptyState
            title={query ? "No matching commits" : "No commits yet"}
            line={
              query ? "Try a different commit message, author, branch, or SHA." : undefined
            }
          />
        ) : (
          <>
            <GitCommitGraph
              commits={filtered}
              selected={selectedSha}
              onSelect={(sha) => {
                const found = filtered.find((c) => c.sha === sha);
                if (found) onSelectCommit(found);
              }}
              formatDate={relativeTime}
              actions={{
                ...(onExplainCommit ? { onExplain: onExplainCommit } : {}),
                ...(onCreateBranchFromCommit
                  ? { onCreateBranch: (c) => onCreateBranchFromCommit(c.sha) }
                  : {}),
              }}
            />
            {hasMore && !query ? (
              <div className="flex justify-center py-2">
                <Button variant="quiet" onClick={() => void load(commits.length, true)}>
                  Load more commits
                </Button>
              </div>
            ) : null}
          </>
        )}
        {onCreateTagFromCommit && selectedSha ? (
          <div className="mt-1 flex items-center justify-between gap-1 border-t px-2 pt-2">
            <Text size="meta" tone="muted">
              Selected {selectedSha.slice(0, 7)}
            </Text>
            <div className="flex items-center gap-1">
              <Button
                size="sm"
                variant="quiet"
                onClick={() => onOpenGitManager("rebase", selectedSha)}
              >
                Rebase / Reset
              </Button>
              <Button
                size="sm"
                variant="quiet"
                onClick={() => onCreateTagFromCommit(selectedSha)}
              >
                Tag
              </Button>
            </div>
          </div>
        ) : null}
      </div>
    </div>
  );
}
