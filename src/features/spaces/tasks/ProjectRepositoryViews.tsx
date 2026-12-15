import {
  AlignJustify,
  CheckCircle2,
  CircleDot,
  Clock,
  Columns2,
  ExternalLink,
  GitBranch,
  GitMerge,
  GitPullRequest,
  MessageSquare,
  Plus,
  RefreshCw,
  Upload,
  XCircle,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Button,
  DiffFileHeader,
  DiffView,
  EmptyState,
  ErrorState,
  FramedBar,
  IconButton,
  Input,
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
import { pickPaths } from "@/shared/lib/file_pick";
import { openExternalLink } from "@/shared/platform/open_external_link";
import {
  repositoryForgeAPI,
  type ForgeIssue,
  type ForgePullRequest,
  type GitCommitItem,
  type GitDiffFile,
  type GitPatchDiff,
} from "@/features/agents/project_repository";
import { tasksAPI } from "./tasks_api";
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

function reviewLabel(decision?: string | null): string | null {
  if (!decision) return null;
  if (decision === "APPROVED") return "Approved";
  if (decision === "CHANGES_REQUESTED") return "Changes requested";
  if (decision === "REVIEW_REQUIRED") return "Review required";
  return decision.replace(/_/g, " ");
}

function DiffFilesPane({
  files,
  selectedPath,
  layout,
  onLayoutChange,
  emptyTitle,
  emptyLine,
}: {
  files: GitDiffFile[];
  selectedPath: string | null;
  layout: "auto" | "unified" | "split";
  onLayoutChange(next: "auto" | "unified" | "split"): void;
  emptyTitle: string;
  emptyLine?: string;
}) {
  const [folded, setFolded] = useState<Record<string, boolean>>({});
  const shown = selectedPath ? files.filter((file) => file.path === selectedPath) : files;
  const totalAdded = files.reduce((sum, file) => sum + file.added, 0);
  const totalRemoved = files.reduce((sum, file) => sum + file.removed, 0);

  if (files.length === 0) {
    return <EmptyState title={emptyTitle} line={emptyLine} />;
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <FramedBar
        size="tools"
        start={
          <div className="flex items-center gap-2">
            <Text size="meta" tone="muted">
              {files.length === 1 ? "1 file changed" : `${files.length} files changed`}
            </Text>
            <Text size="meta" className="text-tone-added">
              +{totalAdded}
            </Text>
            <Text size="meta" tone="danger">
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
        {shown.map((file) => {
          const open = !folded[file.path];
          return (
            <div key={file.path} className="border-b border-charcoal-border last:border-b-0">
              <DiffFileHeader
                path={file.path}
                previousPath={file.previousPath ?? undefined}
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
  const [diff, setDiff] = useState<GitPatchDiff | null>(null);
  const [selectedFile, setSelectedFile] = useState<string | null>(null);
  const [diffLayout, setDiffLayout] = useState<"auto" | "unified" | "split">("auto");
  const [commitMessage, setCommitMessage] = useState("");
  const [committing, setCommitting] = useState(false);
  const [issues, setIssues] = useState<ForgeIssue[]>([]);
  const [prs, setPrs] = useState<ForgePullRequest[]>([]);
  const [selectedPrNumber, setSelectedPrNumber] = useState<number | null>(null);
  const [commits, setCommits] = useState<GitCommitItem[]>([]);
  const [selectedSha, setSelectedSha] = useState<string | null>(null);
  const [commitDiff, setCommitDiff] = useState<GitPatchDiff | null>(null);
  const [commitDiffLoading, setCommitDiffLoading] = useState(false);
  const [commitDiffError, setCommitDiffError] = useState<string | null>(null);

  const load = useCallback(async () => {
    if (!checkout) return;
    setLoading(true);
    setError(null);
    try {
      if (surface === "diffs") {
        const result = await repositoryForgeAPI.diffBase(
          checkout,
          project.repository_default_branch || undefined,
        );
        setDiff(result);
        setSelectedFile(null);
      }
      if (surface === "issues") setIssues(await repositoryForgeAPI.issues(checkout));
      if (surface === "prs") {
        const list = await repositoryForgeAPI.pullRequests(checkout);
        setPrs(list);
        setSelectedPrNumber((prev) =>
          prev && list.some((pr) => pr.number === prev) ? prev : (list[0]?.number ?? null),
        );
      }
      if (surface === "commits") {
        const list = await repositoryForgeAPI.commits(checkout, 100);
        setCommits(list);
        setSelectedSha((prev) =>
          prev && list.some((commit) => commit.sha === prev) ? prev : (list[0]?.sha ?? null),
        );
      }
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Couldn't load repository data.");
    } finally {
      setLoading(false);
    }
  }, [checkout, surface, project.repository_default_branch]);

  useEffect(() => {
    setQuery("");
    void load();
  }, [load]);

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

  const handleCommit = async (push: boolean) => {
    if (!checkout || !commitMessage.trim()) return;
    setCommitting(true);
    try {
      await repositoryForgeAPI.commitAndPush(checkout, commitMessage.trim(), push);
      setCommitMessage("");
      notify({ message: push ? "Committed and pushed." : "Committed changes." });
      await load();
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Commit failed.",
        tone: "error",
      });
    } finally {
      setCommitting(false);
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

  const filteredDiffFiles = useMemo(() => {
    const files = diff?.files ?? [];
    const q = query.trim().toLowerCase();
    if (!q) return files;
    return files.filter((file) => file.path.toLowerCase().includes(q));
  }, [diff, query]);

  const filteredIssues = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return issues;
    return issues.filter(
      (item) =>
        item.title.toLowerCase().includes(q) ||
        String(item.number).includes(q) ||
        item.author.toLowerCase().includes(q) ||
        item.labels.some((label) => label.toLowerCase().includes(q)),
    );
  }, [issues, query]);

  const filteredPrs = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return prs;
    return prs.filter(
      (item) =>
        item.title.toLowerCase().includes(q) ||
        String(item.number).includes(q) ||
        item.headRef.toLowerCase().includes(q) ||
        item.author.toLowerCase().includes(q),
    );
  }, [prs, query]);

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
  const branchLabel = project.repository_default_branch || diff?.refLabel || "";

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
      <section aria-label="Repository setup" className="flex min-h-0 flex-1 flex-col">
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
                <Button
                  variant="primary"
                  disabled={busy}
                  onClick={() => void cloneRepo()}
                >
                  Clone repository
                </Button>
                <Button
                  variant="secondary"
                  disabled={busy}
                  onClick={() => void locateFolder()}
                >
                  Locate folder
                </Button>
              </div>
            </RowGroup>
          </div>
        </div>
      </section>
    );
  }

  const label =
    surface === "diffs"
      ? "Diffs"
      : surface === "issues"
        ? "Issues"
        : surface === "prs"
          ? "Pull requests"
          : "Commits";
  const selectedPr = filteredPrs.find((pr) => pr.number === selectedPrNumber) ?? filteredPrs[0] ?? null;
  const selectedCommit =
    filteredCommits.find((commit) => commit.sha === selectedSha) ?? filteredCommits[0] ?? null;

  return (
    <section aria-label={label} className="flex min-h-0 min-w-0 flex-1 flex-col">
      <FramedBar
        size="tools"
        start={
          <SearchField
            framed
            containerClassName="w-full max-w-sm"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onClear={() => setQuery("")}
            placeholder={`Filter ${label.toLowerCase()}…`}
            aria-label={`Filter ${label.toLowerCase()}`}
          />
        }
      >
        {repoLabel ? (
          <div className="hidden items-center gap-1.5 sm:flex">
            <GitBranch className="size-3.5 shrink-0 text-cream-muted" aria-hidden="true" />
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
        <IconButton label="Refresh" onClick={() => void load()}>
          <RefreshCw />
        </IconButton>
      </FramedBar>

      {loading ? (
        <PaneLoading label={`Loading ${label.toLowerCase()}`} />
      ) : error ? (
        <ErrorState
          title={`Couldn't load ${label.toLowerCase()}`}
          line={error}
          action={{ label: "Try again", onClick: () => void load() }}
        />
      ) : surface === "diffs" ? (
        <SplitPanes direction="horizontal" className="min-h-0 flex-1">
          <SplitPane defaultSize={28} minSize={18} maxSize={45}>
            <div className="flex h-full min-h-0 flex-col">
              <div className="flex flex-col gap-2 border-b border-charcoal-border p-3">
                <Input
                  aria-label="Commit message"
                  placeholder="Commit message…"
                  value={commitMessage}
                  disabled={committing}
                  onChange={(event) => setCommitMessage(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
                      void handleCommit(false);
                    }
                  }}
                />
                <div className="flex items-center gap-1.5">
                  <Button
                    variant="secondary"
                    className="flex-1"
                    disabled={committing || !commitMessage.trim()}
                    onClick={() => void handleCommit(false)}
                  >
                    Commit
                  </Button>
                  <IconButton
                    label="Commit and push"
                    variant="primary"
                    disabled={committing || !commitMessage.trim()}
                    onClick={() => void handleCommit(true)}
                  >
                    <Upload />
                  </IconButton>
                </div>
              </div>
              <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto p-1.5">
                {filteredDiffFiles.length === 0 ? (
                  <div className="p-3">
                    <Text size="meta" tone="muted">
                      No changed files against {branchLabel || "base"}.
                    </Text>
                  </div>
                ) : (
                  <div className="flex flex-col gap-0.5">
                    <Pressable
                      wash="row"
                      selected={selectedFile === null}
                      onClick={() => setSelectedFile(null)}
                      className="flex items-center justify-between gap-2 rounded-lg px-2.5 py-1.5"
                    >
                      <Text size="control" weight="medium">
                        All files ({filteredDiffFiles.length})
                      </Text>
                    </Pressable>
                    {filteredDiffFiles.map((file) => (
                      <Pressable
                        key={file.path}
                        wash="row"
                        selected={selectedFile === file.path}
                        onClick={() => setSelectedFile(file.path)}
                        className="flex items-center justify-between gap-2 rounded-lg px-2.5 py-1.5"
                      >
                        <OverflowFadeText className="min-w-0 flex-1 text-control">
                          {file.path}
                        </OverflowFadeText>
                        <span className="flex shrink-0 items-center gap-1.5 text-caption">
                          {file.added ? <span className="text-tone-added">+{file.added}</span> : null}
                          {file.removed ? <span className="text-danger">-{file.removed}</span> : null}
                        </span>
                      </Pressable>
                    ))}
                  </div>
                )}
              </div>
            </div>
          </SplitPane>
          <SplitHandle direction="horizontal" seam label="Resize panes" />
          <SplitPane>
            <DiffFilesPane
              files={filteredDiffFiles}
              selectedPath={selectedFile}
              layout={diffLayout}
              onLayoutChange={setDiffLayout}
              emptyTitle="No changes against base"
              emptyLine={`Your branch matches ${branchLabel || "the default branch"}.`}
            />
          </SplitPane>
        </SplitPanes>
      ) : surface === "commits" ? (
        filteredCommits.length === 0 ? (
          <EmptyState title={query ? "No matching commits" : "No commits found"} />
        ) : (
          <SplitPanes direction="horizontal" className="min-h-0 flex-1">
            <SplitPane defaultSize={34} minSize={20} maxSize={50}>
              <div className="misty-scrollbar-stable h-full overflow-y-auto p-1.5">
                <div className="flex flex-col gap-0.5">
                  {filteredCommits.map((commit) => (
                    <Pressable
                      key={commit.sha}
                      wash="row"
                      selected={selectedCommit?.sha === commit.sha}
                      onClick={() => setSelectedSha(commit.sha)}
                      className="flex flex-col gap-0.5 rounded-lg px-2.5 py-2 text-left"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <OverflowFadeText className="min-w-0 flex-1 text-control font-medium">
                          {commit.subject}
                        </OverflowFadeText>
                        <Text size="caption" tone="muted" className="shrink-0">
                          {commit.shortSha}
                        </Text>
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <Text size="meta" tone="muted">
                          {commit.author}
                        </Text>
                        <Text size="caption" tone="muted">
                          {shortDate(commit.dateIso)}
                        </Text>
                      </div>
                    </Pressable>
                  ))}
                </div>
              </div>
            </SplitPane>
            <SplitHandle direction="horizontal" seam label="Resize panes" />
            <SplitPane>
              <div className="flex h-full min-h-0 flex-col">
                {selectedCommit ? (
                  <div className="flex items-center justify-between gap-3 border-b border-charcoal-border px-4 py-2.5">
                    <div className="min-w-0">
                      <OverflowFadeText className="text-control font-semibold text-cream-bright">
                        {selectedCommit.subject}
                      </OverflowFadeText>
                      <Text size="meta" tone="muted">
                        {selectedCommit.author}, {selectedCommit.shortSha}
                        {selectedCommit.dateIso ? `, ${shortDate(selectedCommit.dateIso)}` : ""}
                      </Text>
                    </div>
                  </div>
                ) : null}
                {commitDiffLoading ? (
                  <PaneLoading label="Loading commit diff" />
                ) : commitDiffError ? (
                  <ErrorState title="Couldn't load commit diff" line={commitDiffError} />
                ) : (
                  <DiffFilesPane
                    files={commitDiff?.files ?? []}
                    selectedPath={null}
                    layout={diffLayout}
                    onLayoutChange={setDiffLayout}
                    emptyTitle="Select a commit"
                  />
                )}
              </div>
            </SplitPane>
          </SplitPanes>
        )
      ) : surface === "prs" ? (
        filteredPrs.length === 0 ? (
          <EmptyState
            title={query ? "No matching pull requests" : "No open pull requests"}
            line={
              query
                ? "Try clearing your filter to see all open pull requests."
                : `Open pull requests for ${repoLabel || "this repository"} will appear here with checks and reviews.`
            }
            action={
              !query && webUrl
                ? { label: "Open on GitHub", onClick: () => void openExternalLink(`${webUrl}/pulls`) }
                : undefined
            }
          />
        ) : (
          <SplitPanes direction="horizontal" className="min-h-0 flex-1">
            <SplitPane defaultSize={38} minSize={22} maxSize={55}>
              <div className="misty-scrollbar-stable h-full overflow-y-auto p-1.5">
                <div className="flex flex-col gap-0.5">
                  {filteredPrs.map((pr) => {
                    const failedChecks = (pr.checks ?? []).filter((c) => c.status === "fail").length;
                    const passedChecks = (pr.checks ?? []).filter((c) => c.status === "pass").length;
                    const totalChecks = pr.checks?.length ?? 0;
                    const decision = reviewLabel(pr.reviewDecision);
                    return (
                      <Pressable
                        key={pr.number}
                        wash="row"
                        selected={selectedPr?.number === pr.number}
                        onClick={() => setSelectedPrNumber(pr.number)}
                        className="flex flex-col gap-1 rounded-lg px-2.5 py-2 text-left"
                      >
                        <div className="flex items-center gap-2">
                          <GitPullRequest
                            className="size-4 shrink-0 text-cream-muted"
                            aria-hidden="true"
                          />
                          <OverflowFadeText className="min-w-0 flex-1 text-control font-medium">
                            {`#${pr.number} ${pr.title}`}
                          </OverflowFadeText>
                          {pr.isDraft ? (
                            <Text size="caption" tone="muted">
                              Draft
                            </Text>
                          ) : null}
                        </div>
                        <div className="flex items-center justify-between gap-2 pl-6">
                          <OverflowFadeText className="min-w-0 text-meta text-cream-muted">
                            {`${pr.headRef} → ${pr.baseRef}, ${pr.author}`}
                          </OverflowFadeText>
                          <div className="flex shrink-0 items-center gap-2">
                            {decision ? (
                              <Text size="caption" tone="muted">
                                {decision}
                              </Text>
                            ) : null}
                            {totalChecks > 0 ? (
                              <Text
                                size="caption"
                                tone={failedChecks > 0 ? "danger" : "muted"}
                              >
                                {`${passedChecks}/${totalChecks}`}
                              </Text>
                            ) : null}
                          </div>
                        </div>
                      </Pressable>
                    );
                  })}
                </div>
              </div>
            </SplitPane>
            <SplitHandle direction="horizontal" seam label="Resize panes" />
            <SplitPane>
              {selectedPr ? (
                <div className="misty-scrollbar-stable flex h-full flex-col gap-4 overflow-y-auto p-4">
                  <div className="flex items-start justify-between gap-3 border-b border-charcoal-border pb-3">
                    <div className="min-w-0">
                      <Text size="title" weight="semibold" tone="bright" wrap>
                        {`#${selectedPr.number} ${selectedPr.title}`}
                      </Text>
                      <Text size="meta" tone="muted" className="mt-1 block">
                        {`${selectedPr.headRef} → ${selectedPr.baseRef}, opened by ${selectedPr.author}`}
                        {selectedPr.isDraft ? ", Draft" : ""}
                        {reviewLabel(selectedPr.reviewDecision)
                          ? `, ${reviewLabel(selectedPr.reviewDecision)}`
                          : ""}
                      </Text>
                    </div>
                    <div className="flex shrink-0 items-center gap-1">
                      <IconButton
                        label={`Merge #${selectedPr.number}`}
                        variant="primary"
                        disabled={selectedPr.isDraft}
                        onClick={() =>
                          checkout &&
                          void repositoryForgeAPI
                            .mergePullRequest(checkout, selectedPr.number, false)
                            .then(() => {
                              notify({ message: `Merged #${selectedPr.number}.` });
                              return load();
                            })
                            .catch((cause) =>
                              notify({
                                message: cause instanceof Error ? cause.message : "Merge failed.",
                                tone: "error",
                              }),
                            )
                        }
                      >
                        <GitMerge />
                      </IconButton>
                      {selectedPr.url ? (
                        <IconButton
                          label={`Open #${selectedPr.number} in browser`}
                          onClick={() => void openExternalLink(selectedPr.url)}
                        >
                          <ExternalLink />
                        </IconButton>
                      ) : null}
                    </div>
                  </div>

                  {(selectedPr.checks?.length ?? 0) > 0 ? (
                    <div className="flex flex-col gap-1.5">
                      <Text size="meta" weight="medium" tone="muted">
                        Checks
                      </Text>
                      <RowGroup>
                        {selectedPr.checks!.map((check) => (
                          <div
                            key={check.name}
                            className="flex items-center justify-between gap-2 px-3 py-2"
                          >
                            <div className="flex min-w-0 items-center gap-2">
                              {check.status === "pass" ? (
                                <CheckCircle2
                                  className="size-4 shrink-0 text-tone-added"
                                  aria-hidden="true"
                                />
                              ) : check.status === "fail" ? (
                                <XCircle
                                  className="size-4 shrink-0 text-danger"
                                  aria-hidden="true"
                                />
                              ) : (
                                <Clock
                                  className="size-4 shrink-0 text-cream-muted"
                                  aria-hidden="true"
                                />
                              )}
                              <OverflowFadeText className="text-control">
                                {check.name}
                              </OverflowFadeText>
                            </div>
                            {check.url ? (
                              <IconButton
                                label={`Open ${check.name}`}
                                onClick={() => void openExternalLink(check.url!)}
                              >
                                <ExternalLink />
                              </IconButton>
                            ) : null}
                          </div>
                        ))}
                      </RowGroup>
                    </div>
                  ) : null}

                  {(selectedPr.reviewComments?.length ?? 0) > 0 ? (
                    <div className="flex flex-col gap-1.5">
                      <Text size="meta" weight="medium" tone="muted">
                        Review comments
                      </Text>
                      <RowGroup>
                        {selectedPr.reviewComments!.map((comment) => (
                          <div key={comment.id} className="flex flex-col gap-1 px-3 py-2.5">
                            <div className="flex items-center justify-between gap-2">
                              <div className="flex items-center gap-1.5">
                                <MessageSquare
                                  className="size-3.5 shrink-0 text-cream-muted"
                                  aria-hidden="true"
                                />
                                <Text size="meta" weight="medium">
                                  {comment.author}
                                </Text>
                              </div>
                              {comment.path ? (
                                <Text size="caption" tone="muted">
                                  {comment.line ? `${comment.path}:${comment.line}` : comment.path}
                                </Text>
                              ) : null}
                            </div>
                            <Text size="control" wrap>
                              {comment.body}
                            </Text>
                          </div>
                        ))}
                      </RowGroup>
                    </div>
                  ) : null}
                </div>
              ) : (
                <EmptyState title="Select a pull request" />
              )}
            </SplitPane>
          </SplitPanes>
        )
      ) : filteredIssues.length === 0 ? (
        <EmptyState
          title={query ? "No matching issues" : "No open issues"}
          line={
            query
              ? "Try clearing your filter to see all open issues."
              : `Open issues for ${repoLabel || "this repository"} will appear here.`
          }
          action={
            !query && webUrl
              ? { label: "Open on GitHub", onClick: () => void openExternalLink(`${webUrl}/issues`) }
              : undefined
          }
        />
      ) : (
        <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto p-3">
          <RowGroup>
            {filteredIssues.map((issue) => (
              <div
                key={issue.number}
                className="flex items-center justify-between gap-3 rounded-lg px-3 py-2.5 hover:bg-control-hover"
              >
                <Pressable
                  onClick={() => issue.url && void openExternalLink(issue.url)}
                  className="flex min-w-0 flex-1 items-start gap-2.5 text-left"
                >
                  <CircleDot
                    className="mt-0.5 size-4 shrink-0 text-cream-muted"
                    aria-hidden="true"
                  />
                  <div className="min-w-0 flex-1">
                    <OverflowFadeText className="text-control font-medium">
                      {`#${issue.number} ${issue.title}`}
                    </OverflowFadeText>
                    <Text as="p" bare size="meta" tone="muted">
                      {issue.author}
                      {issue.labels.length ? `, ${issue.labels.join(", ")}` : ""}
                    </Text>
                  </div>
                </Pressable>
                <div className="flex shrink-0 items-center gap-0.5">
                  <IconButton
                    label={`Create task from #${issue.number}`}
                    onClick={() => void createTaskFromIssue(issue)}
                  >
                    <Plus />
                  </IconButton>
                  {issue.url ? (
                    <IconButton
                      label={`Open #${issue.number} in browser`}
                      onClick={() => void openExternalLink(issue.url)}
                    >
                      <ExternalLink />
                    </IconButton>
                  ) : null}
                </div>
              </div>
            ))}
          </RowGroup>
        </div>
      )}
    </section>
  );
}
