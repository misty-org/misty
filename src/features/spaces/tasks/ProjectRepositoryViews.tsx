import {
  CircleDot,
  Download,
  ExternalLink,
  FolderOpen,
  GitBranch,
  GitPullRequest,
  Plus,
  RefreshCw,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Button,
  EmptyState,
  ErrorState,
  FramedBar,
  IconButton,
  PaneLoading,
  SearchField,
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
} from "@/features/agents/context-panel/repository_forge_api";
import { tasksAPI } from "./tasks_api";
import { type SpaceProject } from "./task_types";
import {
  shortRepoName,
  useProjectCheckout,
  useProjectRepositoryStore,
} from "./project_repository_store";

export type ProjectRepoSurface = "issues" | "prs" | "commits";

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
  const [issues, setIssues] = useState<ForgeIssue[]>([]);
  const [prs, setPrs] = useState<ForgePullRequest[]>([]);
  const [commits, setCommits] = useState<GitCommitItem[]>([]);

  const load = useCallback(async () => {
    if (!checkout) return;
    setLoading(true);
    setError(null);
    try {
      if (surface === "issues") setIssues(await repositoryForgeAPI.issues(checkout));
      if (surface === "prs") setPrs(await repositoryForgeAPI.pullRequests(checkout));
      if (surface === "commits") setCommits(await repositoryForgeAPI.commits(checkout, 100));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Couldn't load repository data.");
    } finally {
      setLoading(false);
    }
  }, [checkout, surface]);

  useEffect(() => {
    setQuery("");
    void load();
  }, [load]);

  const linkRepo = async () => {
    setBusy(true);
    try {
      const [picked] = await pickPaths({ folders: true, title: "Choose a Git repository folder" });
      if (!picked) return;
      const info = await repositoryForgeAPI.remoteInfo(picked);
      if (project.can_manage) {
        await tasksAPI.updateProject(spaceId, project.id, {
          repository_url: info.url,
          repository_default_branch: info.defaultBranch,
        });
      }
      setCheckout(project.id, info.root || picked);
      notify({ message: `Linked ${shortRepoName(info.url)}.` });
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn't link that repository.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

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

  if (!project.repository_url && !checkout) {
    return (
      <div className="flex min-h-0 flex-1 items-center justify-center p-6">
        <div className="flex max-w-md flex-col items-center gap-4 text-center">
          <EmptyState
            title="No repository linked"
            line="Link a Git repository to this project so everyone in this Space can clone it and browse issues, pull requests, and commits."
          />
          <div className="flex flex-wrap items-center justify-center gap-2">
            {project.can_manage ? (
              <Button variant="primary" icon={GitBranch} disabled={busy} onClick={() => void linkRepo()}>
                Link repository
              </Button>
            ) : null}
            <Button variant="secondary" onClick={onOpenSettings}>
              Project settings
            </Button>
          </div>
        </div>
      </div>
    );
  }

  if (!checkout && project.repository_url) {
    return (
      <div className="flex min-h-0 flex-1 items-center justify-center p-6">
        <div className="flex max-w-md flex-col items-center gap-4 text-center">
          <EmptyState
            title={`Clone ${shortRepoName(project.repository_url)}`}
            line={`This project is linked to ${project.repository_url}. Clone it on this computer to browse issues, pull requests, and commits.`}
          />
          <div className="flex flex-wrap items-center justify-center gap-2">
            <Button variant="primary" icon={Download} disabled={busy} onClick={() => void cloneRepo()}>
              Clone repository
            </Button>
            <Button variant="secondary" icon={FolderOpen} disabled={busy} onClick={() => void locateFolder()}>
              Locate existing folder
            </Button>
          </div>
        </div>
      </div>
    );
  }

  const label =
    surface === "issues" ? "Issues" : surface === "prs" ? "Pull requests" : "Commits";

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
        {project.repository_url ? (
          <Text as="span" bare size="meta" tone="muted" className="hidden sm:inline">
            {shortRepoName(project.repository_url)}
          </Text>
        ) : null}
        <IconButton label="Refresh" onClick={() => void load()}>
          <RefreshCw />
        </IconButton>
      </FramedBar>

      <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto">
        {loading ? (
          <PaneLoading label={`Loading ${label.toLowerCase()}`} />
        ) : error ? (
          <ErrorState
            title={`Couldn't load ${label.toLowerCase()}`}
            line={error}
            action={{ label: "Try again", onClick: () => void load() }}
          />
        ) : surface === "issues" ? (
          filteredIssues.length === 0 ? (
            <EmptyState title={query ? "No matching issues" : "No open issues"} />
          ) : (
            <div className="divide-y divide-edge">
              {filteredIssues.map((issue) => (
                <div
                  key={issue.number}
                  className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 hover:bg-row-hover"
                >
                  <button
                    type="button"
                    onClick={() => issue.url && void openExternalLink(issue.url)}
                    className="flex min-w-0 flex-1 items-start gap-2.5 text-left"
                  >
                    <CircleDot className="mt-0.5 size-4 shrink-0 text-ink-muted" aria-hidden="true" />
                    <div className="min-w-0">
                      <Text as="p" bare size="control" className="truncate">
                        #{issue.number} {issue.title}
                      </Text>
                      <Text as="p" bare size="meta" tone="muted">
                        {issue.author}
                        {issue.labels.length ? ` · ${issue.labels.join(", ")}` : ""}
                      </Text>
                    </div>
                  </button>
                  <div className="flex shrink-0 items-center gap-1.5">
                    <Button
                      size="sm"
                      variant="secondary"
                      icon={Plus}
                      onClick={() => void createTaskFromIssue(issue)}
                    >
                      Create task
                    </Button>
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
            </div>
          )
        ) : surface === "prs" ? (
          filteredPrs.length === 0 ? (
            <EmptyState title={query ? "No matching pull requests" : "No open pull requests"} />
          ) : (
            <div className="divide-y divide-edge">
              {filteredPrs.map((pr) => (
                <div
                  key={pr.number}
                  className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 hover:bg-row-hover"
                >
                  <button
                    type="button"
                    onClick={() => pr.url && void openExternalLink(pr.url)}
                    className="flex min-w-0 flex-1 items-start gap-2.5 text-left"
                  >
                    <GitPullRequest
                      className="mt-0.5 size-4 shrink-0 text-ink-muted"
                      aria-hidden="true"
                    />
                    <div className="min-w-0">
                      <Text as="p" bare size="control" className="truncate">
                        #{pr.number} {pr.title}
                        {pr.isDraft ? " (Draft)" : ""}
                      </Text>
                      <Text as="p" bare size="meta" tone="muted">
                        {pr.headRef} → {pr.baseRef} · {pr.author}
                      </Text>
                    </div>
                  </button>
                  <div className="flex shrink-0 items-center gap-1.5">
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={pr.isDraft}
                      onClick={() =>
                        checkout &&
                        void repositoryForgeAPI
                          .mergePullRequest(checkout, pr.number, false)
                          .then(() => {
                            notify({ message: `Merged #${pr.number}.` });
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
                      Merge
                    </Button>
                    {pr.url ? (
                      <IconButton
                        label={`Open #${pr.number} in browser`}
                        onClick={() => void openExternalLink(pr.url)}
                      >
                        <ExternalLink />
                      </IconButton>
                    ) : null}
                  </div>
                </div>
              ))}
            </div>
          )
        ) : filteredCommits.length === 0 ? (
          <EmptyState title={query ? "No matching commits" : "No commits found"} />
        ) : (
          <div className="divide-y divide-edge">
            {filteredCommits.map((commit) => (
              <div
                key={commit.sha}
                className="flex items-center justify-between gap-3 px-4 py-2.5 hover:bg-row-hover"
              >
                <div className="min-w-0">
                  <Text as="p" bare size="control" className="truncate">
                    {commit.subject}
                  </Text>
                  <Text as="p" bare size="meta" tone="muted">
                    {commit.shortSha} · {commit.author}
                  </Text>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </section>
  );
}
