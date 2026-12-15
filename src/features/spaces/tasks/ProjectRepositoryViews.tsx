import {
  AlignJustify,
  Columns2,
  ExternalLink,
  GitBranch,
  RefreshCw,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Badge,
  Button,
  DiffFileHeader,
  DiffView,
  EmptyState,
  ErrorState,
  FramedBar,
  IconButton,
  OverflowFadeText,
  PaneLoading,
  Pressable,
  RowGroup,
  SearchField,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Text,
  notify,
} from "@misty/ui";
import { FileNameIcon } from "@/features/files/picker/FileNameIcon";
import { pickPaths } from "@/shared/lib/file_pick";
import { openExternalLink } from "@/shared/platform/open_external_link";
import {
  repositoryForgeAPI,
  type ForgeIssue,
  type GitCommitItem,
  type GitDiffFile,
  type GitPatchDiff,
} from "@/features/agents/project_repository";
import { ForgeUserAvatar, forgeKindFromUrl } from "./forge_visuals";
import { tasksAPI } from "./tasks_api";
import { ProjectDiffsView } from "./ProjectDiffsView";
import { ProjectIssuesView } from "./ProjectIssuesView";
import { ProjectPullRequestsView } from "./ProjectPullRequestsView";
import { type SpaceProject } from "./task_types";
import {
  shortRepoName,
  useProjectCheckout,
  useProjectRepositoryStore,
} from "./project_repository_store";

export type ProjectRepoSurface = "diffs" | "issues" | "prs" | "commits";

function shortDate(iso: string): string {
  const parsed = Date.parse(iso);
  if (Number.isNaN(parsed)) return "";
  const diffSec = Math.max(0, Math.round((Date.now() - parsed) / 1000));
  if (diffSec < 60) return "just now";
  const mins = Math.round(diffSec / 60);
  if (mins < 60) return `${mins}m ago`;
  const hours = Math.round(mins / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.round(hours / 24);
  if (days < 30) return `${days}d ago`;
  return new Date(parsed).toLocaleDateString();
}

function repoWebUrl(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (/^https?:\/\//i.test(trimmed)) return trimmed.replace(/\.git$/i, "");
  const ssh = /^git@([^:]+):(.+?)(?:\.git)?$/i.exec(trimmed);
  if (ssh) return `https://${ssh[1]}/${ssh[2]}`;
  return null;
}

function fileNameFromPath(path: string): string {
  const cut = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return cut >= 0 ? path.slice(cut + 1) : path;
}

function CommitDiffFiles({
  files,
  layout,
  onLayoutChange,
}: {
  files: GitDiffFile[];
  layout: "auto" | "unified" | "split";
  onLayoutChange(next: "auto" | "unified" | "split"): void;
}) {
  const [folded, setFolded] = useState<Record<string, boolean>>({});
  const totalAdded = files.reduce((sum, file) => sum + file.added, 0);
  const totalRemoved = files.reduce((sum, file) => sum + file.removed, 0);

  if (files.length === 0) {
    return <EmptyState title="Select a commit" />;
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      <FramedBar
        size="tools"
        start={
          <div className="flex items-center gap-2">
            <Text size="meta" tone="muted">
              {files.length === 1 ? "1 file changed" : `${files.length} files changed`}
            </Text>
            <Text size="meta" className="font-mono text-tone-green tabular-nums">
              +{totalAdded}
            </Text>
            <Text size="meta" className="font-mono text-tone-red tabular-nums">
              -{totalRemoved}
            </Text>
          </div>
        }
      >
        <div role="group" aria-label="Diff layout" className="flex items-center gap-0.5">
          <IconButton
            label="Unified diff"
            variant={layout === "unified" ? "secondary" : "quiet"}
            aria-pressed={layout === "unified"}
            onClick={() => onLayoutChange("unified")}
          >
            <AlignJustify />
          </IconButton>
          <IconButton
            label="Split diff"
            variant={layout === "split" || layout === "auto" ? "secondary" : "quiet"}
            aria-pressed={layout === "split" || layout === "auto"}
            onClick={() => onLayoutChange("split")}
          >
            <Columns2 />
          </IconButton>
        </div>
      </FramedBar>
      <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto">
        {files.map((file) => {
          const open = !folded[file.path];
          return (
            <div key={file.path} className="border-b border-charcoal-border last:border-b-0">
              <DiffFileHeader
                path={file.path}
                previousPath={file.previousPath ?? undefined}
                leading={<FileNameIcon name={fileNameFromPath(file.path)} className="size-4" />}
                added={file.added}
                removed={file.removed}
                open={open}
                onToggle={() =>
                  setFolded((prev) => ({ ...prev, [file.path]: !prev[file.path] }))
                }
              />
              {open ? (
                <DiffView
                  header={false}
                  layout={layout}
                  input={{ patch: file.patch, path: file.path }}
                />
              ) : null}
            </div>
          );
        })}
      </div>
    </div>
  );
}

export function ProjectRepositoryViews({
  spaceId,
  project,
  surface,
  onOpenSettings,
  onTaskCreated,
}: {
  spaceId: string;
  project: SpaceProject;
  surface: ProjectRepoSurface;
  onOpenSettings(): void;
  onTaskCreated?: (taskId: string) => void;
}) {
  const checkout = useProjectCheckout(project.id);
  const setCheckout = useProjectRepositoryStore((state) => state.setCheckout);
  const [query, setQuery] = useState("");
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [diffLayout, setDiffLayout] = useState<"auto" | "unified" | "split">("auto");
  const [commits, setCommits] = useState<GitCommitItem[]>([]);
  const [selectedSha, setSelectedSha] = useState<string | null>(null);
  const [commitDiff, setCommitDiff] = useState<GitPatchDiff | null>(null);
  const [commitDiffLoading, setCommitDiffLoading] = useState(false);
  const [commitDiffError, setCommitDiffError] = useState<string | null>(null);

  const loadCommits = useCallback(async () => {
    if (!checkout || surface !== "commits") return;
    setLoading(true);
    setError(null);
    try {
      const list = await repositoryForgeAPI.commits(checkout, 100);
      setCommits(list);
      setSelectedSha((prev) =>
        prev && list.some((commit) => commit.sha === prev) ? prev : (list[0]?.sha ?? null),
      );
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Couldn't load commits.");
    } finally {
      setLoading(false);
    }
  }, [checkout, surface]);

  useEffect(() => {
    setQuery("");
    void loadCommits();
  }, [loadCommits]);

  useEffect(() => {
    if (surface !== "commits" || !checkout || !selectedSha) {
      setCommitDiff(null);
      setCommitDiffError(null);
      return;
    }
    let cancelled = false;
    setCommitDiffLoading(true);
    setCommitDiffError(null);
    void repositoryForgeAPI
      .commitDiff(checkout, selectedSha)
      .then((result) => {
        if (!cancelled) setCommitDiff(result);
      })
      .catch((cause) => {
        if (!cancelled) {
          setCommitDiff(null);
          setCommitDiffError(
            cause instanceof Error ? cause.message : "Couldn't load commit diff.",
          );
        }
      })
      .finally(() => {
        if (!cancelled) setCommitDiffLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [surface, checkout, selectedSha]);

  const cloneRepo = async () => {
    if (!project.repository_url) return;
    setBusy(true);
    try {
      const [parent] = await pickPaths({ folders: true, title: "Choose where to clone" });
      if (!parent) return;
      const cloned = await repositoryForgeAPI.clone(project.repository_url, parent);
      setCheckout(project.id, cloned);
      notify({ message: `Cloned to ${cloned}.` });
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn't clone that repository.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  const locateFolder = async () => {
    setBusy(true);
    try {
      const [picked] = await pickPaths({ folders: true, title: "Locate local checkout" });
      if (!picked) return;
      setCheckout(project.id, picked);
      notify({ message: "Linked local checkout on this device." });
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn't locate that folder.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  const createTaskFromIssue = async (issue: ForgeIssue) => {
    try {
      const created = await tasksAPI.createTask(spaceId, {
        project_id: project.id,
        title: `#${issue.number} ${issue.title}`,
        description: issue.url ? `Linked issue: ${issue.url}` : "",
      });
      notify({ message: `Created task ${created.key}.` });
      onTaskCreated?.(created.id);
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn't create task.",
        tone: "error",
      });
    }
  };

  const filteredCommits = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return commits;
    return commits.filter(
      (item) =>
        item.subject.toLowerCase().includes(q) ||
        item.shortSha.toLowerCase().includes(q) ||
        item.author.toLowerCase().includes(q),
    );
  }, [commits, query]);

  const webUrl = project.repository_url ? repoWebUrl(project.repository_url) : null;
  const repoLabel = project.repository_url ? shortRepoName(project.repository_url) : "";
  const branchLabel = project.repository_default_branch || "";

  if (!project.repository_url && !checkout) {
    return (
      <div className="flex min-h-0 flex-1 items-center justify-center p-6">
        <div className="w-full max-w-md">
          <RowGroup className="gap-4 p-5">
            <div className="flex flex-col gap-1">
              <Text size="page" weight="semibold" tone="bright">
                No repository linked
              </Text>
              <Text size="meta" tone="muted" wrap>
                Link a Git repository to inspect diffs, pull requests, issues, and commit history
                right inside this project.
              </Text>
            </div>
            <div className="flex items-center gap-2">
              <Button variant="primary" onClick={onOpenSettings}>
                Link repository
              </Button>
            </div>
          </RowGroup>
        </div>
      </div>
    );
  }

  if (!checkout && project.repository_url) {
    return (
      <section aria-label="Repository setup" className="flex h-full min-h-0 flex-1 flex-col overflow-hidden">
        <FramedBar
          size="tools"
          start={
            <div className="flex min-w-0 items-center gap-2">
              <GitBranch className="size-4 shrink-0 text-cream-muted" aria-hidden="true" />
              <OverflowFadeText className="text-control font-medium text-cream-bright">
                {repoLabel}
              </OverflowFadeText>
              {branchLabel ? (
                <Text size="meta" tone="muted">
                  {branchLabel}
                </Text>
              ) : null}
            </div>
          }
        >
          {webUrl ? (
            <IconButton label="Open repository in browser" onClick={() => void openExternalLink(webUrl)}>
              <ExternalLink />
            </IconButton>
          ) : null}
        </FramedBar>
        <div className="flex min-h-0 flex-1 items-center justify-center p-6">
          <div className="w-full max-w-md">
            <RowGroup className="gap-4 p-5">
              <div className="flex flex-col gap-1">
                <Text size="page" weight="semibold" tone="bright">
                  {`Clone ${repoLabel}`}
                </Text>
                <Text size="meta" tone="muted" wrap>
                  {project.repository_url}
                </Text>
                <Text size="meta" tone="muted" wrap className="pt-1">
                  Clone a local copy or point to an existing folder on this device to view diffs,
                  pull requests, issues, and commits.
                </Text>
              </div>
              <div className="flex items-center gap-2">
                <Button variant="primary" disabled={busy} onClick={() => void cloneRepo()}>
                  Clone repository
                </Button>
                <Button variant="secondary" disabled={busy} onClick={() => void locateFolder()}>
                  Locate folder
                </Button>
              </div>
            </RowGroup>
          </div>
        </div>
      </section>
    );
  }

  if (surface === "diffs" && checkout) {
    return (
      <ProjectDiffsView
        checkout={checkout}
        repoLabel={repoLabel}
        defaultBranch={branchLabel}
        webUrl={webUrl}
      />
    );
  }

  if (surface === "prs" && checkout) {
    return (
      <ProjectPullRequestsView
        checkout={checkout}
        repoLabel={repoLabel}
        defaultBranch={branchLabel}
        webUrl={webUrl}
      />
    );
  }

  if (surface === "issues" && checkout) {
    return (
      <ProjectIssuesView
        checkout={checkout}
        repoLabel={repoLabel}
        webUrl={webUrl}
        onCreateTask={createTaskFromIssue}
      />
    );
  }

  const selectedCommit =
    filteredCommits.find((commit) => commit.sha === selectedSha) ?? filteredCommits[0] ?? null;

  return (
    <section aria-label="Commits" className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <FramedBar
        size="tools"
        start={
          <SearchField
            framed
            containerClassName="w-full max-w-sm"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onClear={() => setQuery("")}
            placeholder="Filter commits…"
            aria-label="Filter commits"
          />
        }
      >
        {repoLabel ? (
          <div className="hidden items-center gap-1.5 sm:flex">
            <GitBranch className="size-3.5 shrink-0 text-tone-violet" aria-hidden="true" />
            <Text as="span" bare size="meta" tone="muted">
              {branchLabel ? `${repoLabel} (${branchLabel})` : repoLabel}
            </Text>
          </div>
        ) : null}
        {webUrl ? (
          <IconButton label="Open repository in browser" onClick={() => void openExternalLink(webUrl)}>
            <ExternalLink />
          </IconButton>
        ) : null}
        <IconButton label="Refresh" onClick={() => void loadCommits()}>
          <RefreshCw />
        </IconButton>
      </FramedBar>

      {loading ? (
        <PaneLoading label="Loading commits" />
      ) : error ? (
        <ErrorState
          title="Couldn't load commits"
          line={error}
          action={{ label: "Try again", onClick: () => void loadCommits() }}
        />
      ) : filteredCommits.length === 0 ? (
        <EmptyState title={query ? "No matching commits" : "No commits found"} />
      ) : (
        <SplitPanes direction="horizontal" className="min-h-0 flex-1 overflow-hidden">
          <SplitPane defaultSize={34} minSize={20} maxSize={50} className="flex min-h-0 flex-col overflow-hidden">
            <div className="misty-scrollbar-stable h-full min-h-0 flex-1 overflow-y-auto p-1.5">
              <div className="flex flex-col gap-0.5">
                {filteredCommits.map((commit) => (
                  <Pressable
                    key={commit.sha}
                    wash="row"
                    selected={selectedCommit?.sha === commit.sha}
                    onClick={() => setSelectedSha(commit.sha)}
                    className="flex flex-col gap-1.5 rounded-lg px-2.5 py-2 text-left"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <OverflowFadeText className="min-w-0 flex-1 text-control font-medium text-cream-bright">
                        {commit.subject}
                      </OverflowFadeText>
                      <Badge tone="blue" className="shrink-0 font-mono text-micro">
                        {commit.shortSha}
                      </Badge>
                    </div>
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex min-w-0 items-center gap-1.5">
                        <ForgeUserAvatar
                          login={commit.author}
                          forge={forgeKindFromUrl(webUrl)}
                          size="glyph"
                        />
                        <OverflowFadeText className="min-w-0 text-meta text-cream-muted">
                          {commit.author}
                        </OverflowFadeText>
                      </div>
                      <Text size="caption" tone="muted" className="shrink-0 tabular-nums">
                        {shortDate(commit.dateIso)}
                      </Text>
                    </div>
                  </Pressable>
                ))}
              </div>
            </div>
          </SplitPane>
          <SplitHandle direction="horizontal" seam label="Resize panes" />
          <SplitPane className="flex min-h-0 flex-col overflow-hidden">
            <div className="flex h-full min-h-0 flex-col overflow-hidden">
              {selectedCommit ? (
                <div className="flex shrink-0 items-center justify-between gap-3 border-b border-charcoal-border px-4 py-2.5">
                  <div className="flex min-w-0 flex-col gap-1">
                    <OverflowFadeText className="text-control font-semibold text-cream-bright">
                      {selectedCommit.subject}
                    </OverflowFadeText>
                    <div className="flex items-center gap-2 text-meta text-cream-muted">
                      <ForgeUserAvatar
                        login={selectedCommit.author}
                        forge={forgeKindFromUrl(webUrl)}
                        size="glyph"
                      />
                      <Text size="meta" tone="default">
                        {selectedCommit.author}
                      </Text>
                      <Badge tone="blue" className="font-mono text-micro">
                        {selectedCommit.shortSha}
                      </Badge>
                      {selectedCommit.dateIso ? (
                        <Text size="caption" tone="muted">
                          {shortDate(selectedCommit.dateIso)}
                        </Text>
                      ) : null}
                    </div>
                  </div>
                </div>
              ) : null}
              {commitDiffLoading ? (
                <PaneLoading label="Loading commit diff" />
              ) : commitDiffError ? (
                <ErrorState title="Couldn't load commit diff" line={commitDiffError} />
              ) : (
                <CommitDiffFiles
                  files={commitDiff?.files ?? []}
                  layout={diffLayout}
                  onLayoutChange={setDiffLayout}
                />
              )}
            </div>
          </SplitPane>
        </SplitPanes>
      )}
    </section>
  );
}
