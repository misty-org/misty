import { useCallback, useEffect, useRef, useState } from "react";
import { Download, GitBranch, History, RefreshCw, Upload } from "lucide-react";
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
  type CommitGraphEntry,
} from "@misty/ui";
import { relativeTime } from "@misty/work/git/forge_words";
import { useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import type { GitManagerTab } from "./EditorGitManagerDialog";
import { GitUnfinishedBar } from "./GitUnfinishedBar";
import { MissingGitBanner } from "./MissingGitBanner";
import type {
  ProjectAccessClient,
  ProjectGitAvailability,
  ProjectGitCommitSummary,
  ProjectGitRecoveryPoint,
} from "./project_access";
import { useGitActions } from "./use_git_actions";

const PAGE_SIZE = 100;

/** Every branch's commits, and the actions that start from one. */
export function EditorHistoryBlock({
  access,
  root,
  selectedSha,
  onSelectCommit,
  onOpenGitManager,
  hasPendingEdits,
  onExplainCommit,
  onCreateBranchFromCommit,
  onCreateTagFromCommit,
}: {
  access: ProjectAccessClient;
  root: string;
  selectedSha?: string;
  onSelectCommit(commit: CommitGraphEntry): void;
  onOpenGitManager(initialTab?: GitManagerTab, initialRef?: string): void;
  hasPendingEdits?(): boolean;
  onExplainCommit?(commit: CommitGraphEntry): void;
  onCreateBranchFromCommit?(sha: string): void;
  onCreateTagFromCommit?(sha: string): void;
}) {
  const [availability, setAvailability] = useState<ProjectGitAvailability | null>(null);
  const [scope, setScope] = useState<"all" | "head">("all");
  const [query, setQuery] = useState("");
  const [search, setSearch] = useState("");
  const [commits, setCommits] = useState<ProjectGitCommitSummary[]>([]);
  const [recoveryPoints, setRecoveryPoints] = useState<ProjectGitRecoveryPoint[]>([]);
  const [hasMore, setHasMore] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const latest = useRef(0);
  const git = useGitActions({ access, root, hasPendingEdits });

  // Searching reads the whole history, so wait until the person stops typing.
  useEffect(() => {
    const timer = window.setTimeout(() => setSearch(query.trim()), 250);
    return () => window.clearTimeout(timer);
  }, [query]);

  const load = useCallback(
    async (offset = 0) => {
      const mine = ++latest.current;
      setLoading(true);
      try {
        const avail = await access.gitAvailability();
        if (mine !== latest.current) return;
        setAvailability(avail);
        if (!avail.installed) {
          setCommits([]);
          return;
        }
        const [page, points] = await Promise.all([
          access.gitCommits({
            limit: PAGE_SIZE,
            offset,
            all: scope === "all",
            search: search || null,
          }),
          access.gitRecoveryList().catch(() => []),
        ]);
        if (mine !== latest.current) return;
        setError(null);
        setCommits((prev) => (offset > 0 ? [...prev, ...page] : page));
        setHasMore(page.length === PAGE_SIZE);
        setRecoveryPoints(points);
      } catch (err) {
        if (mine === latest.current) setError(err instanceof Error ? err.message : String(err));
      } finally {
        if (mine === latest.current) setLoading(false);
      }
    },
    [access, scope, search],
  );

  useEffect(() => {
    void load();
  }, [load]);

  useCheckoutUpdates(
    root,
    useCallback(() => void load(), [load]),
  );

  if (availability && !availability.installed) {
    return <MissingGitBanner availability={availability} onRetry={() => void load()} />;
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
            wide
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search all commits"
            aria-label="Search all commits"
          />
        </div>
        <IconButton
          label="Fetch all remotes"
          disabled={git.busy}
          onClick={() =>
            void git.run(async () => {
              await access.gitFetch(null, true);
              return { said: "Fetched all remotes." };
            })
          }
        >
          <Download />
        </IconButton>
        <IconButton
          label="Branches, stashes, tags and more"
          onClick={() => onOpenGitManager("branches")}
        >
          <GitBranch />
        </IconButton>
        <IconButton
          label="Force push"
          disabled={git.busy}
          onClick={() => git.ask({ preview: { kind: "forcePush" } })}
        >
          <Upload />
        </IconButton>
        <DropdownMenu>
          <MenuTrigger iconOnly icon={History} label="Undo a Git action" disabled={git.busy} />
          <DropdownMenuContent align="end">
            {recoveryPoints.length === 0 ? (
              <MenuItem label="Nothing to undo yet" disabled onSelect={() => undefined} />
            ) : (
              recoveryPoints
                .slice(0, 10)
                .map((point) => (
                  <MenuItem
                    key={point.id}
                    label={`Undo: ${point.action}`}
                    onSelect={() => git.ask({ preview: { kind: "undo", id: point.id } })}
                  />
                ))
            )}
            <MenuItem label="Find lost commits" onSelect={() => onOpenGitManager("lost")} />
            <MenuItem
              label="Show everything you can undo"
              onSelect={() => onOpenGitManager("recovery")}
            />
          </DropdownMenuContent>
        </DropdownMenu>
        <IconButton label="Refresh history" onClick={() => void load()}>
          <RefreshCw />
        </IconButton>
      </div>
      <Separator />
      <GitUnfinishedBar access={access} root={root} git={git} />
      <div className="misty-scrollbar flex min-h-0 flex-1 flex-col overflow-auto p-1.5">
        {loading && commits.length === 0 ? (
          <PaneLoading label="Read commit history" />
        ) : error ? (
          <ErrorState
            title="Couldn’t read commit history"
            line={error}
            action={{ label: "Try again", onClick: () => void load() }}
          />
        ) : commits.length === 0 ? (
          <EmptyState
            title={search ? "No matching commits" : "No commits yet"}
            line={search ? "Try a message, author, branch or commit hash." : undefined}
          />
        ) : (
          <>
            <GitCommitGraph
              commits={commits}
              selected={selectedSha}
              onSelect={(sha) => {
                const found = commits.find((c) => c.sha === sha);
                if (found) onSelectCommit(found);
              }}
              formatDate={relativeTime}
              actions={{
                ...(onExplainCommit ? { onExplain: onExplainCommit } : {}),
                ...(onCreateBranchFromCommit
                  ? { onCreateBranch: (c) => onCreateBranchFromCommit(c.sha) }
                  : {}),
                ...(onCreateTagFromCommit
                  ? { onCreateTag: (c) => onCreateTagFromCommit(c.sha) }
                  : {}),
                onCherryPick: (c) => git.ask({ preview: { kind: "cherryPick", sha: c.sha } }),
                onRevert: (c) => git.ask({ preview: { kind: "revert", sha: c.sha } }),
                allowMerges: true,
              }}
            />
            {hasMore ? (
              <div className="flex justify-center py-2">
                <Button
                  variant="quiet"
                  disabled={loading}
                  onClick={() => void load(commits.length)}
                >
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
              <Button size="sm" variant="quiet" onClick={() => onCreateTagFromCommit(selectedSha)}>
                Tag
              </Button>
            </div>
          </div>
        ) : null}
      </div>
      {git.dialog}
    </div>
  );
}
