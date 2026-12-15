import {
  AlignJustify,
  ArrowDownToLine,
  Columns2,
  ExternalLink,
  Filter,
  GitBranch,
  Minus,
  Plus,
  RefreshCw,
  Undo2,
  Upload,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Badge,
  Button,
  DiffFileHeader,
  DiffView,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  EmptyState,
  ErrorState,
  FramedBar,
  IconButton,
  MenuRadioGroup,
  MenuRadioItem,
  OverflowFadeText,
  PaneLoading,
  Pressable,
  RowTools,
  SearchField,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Text,
  Textarea,
  ToolPath,
  notify,
  useConfirmDelete,
} from "@misty/ui";
import { FileNameIcon } from "@/features/files/picker/FileNameIcon";
import { openExternalLink } from "@/shared/platform/open_external_link";
import {
  repositoryForgeAPI,
  type GitPatchDiff,
  type GitRepoStatus,
  type WorkingDiffScope,
} from "@/features/agents/project_repository";
import { GitFileStatusBadge } from "./forge_visuals";

const scopeLabels: Record<WorkingDiffScope, string> = {
  all: "Working tree",
  staged: "Staged",
  unstaged: "Unstaged",
  base: "Against base",
};

function fileNameFromPath(path: string): string {
  const cut = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return cut >= 0 ? path.slice(cut + 1) : path;
}

export function ProjectDiffsView({
  checkout,
  repoLabel,
  defaultBranch,
  webUrl,
}: {
  checkout: string;
  repoLabel: string;
  defaultBranch: string;
  webUrl: string | null;
}) {
  const [scope, setScope] = useState<WorkingDiffScope>("all");
  const [query, setQuery] = useState("");
  const [status, setStatus] = useState<GitRepoStatus | null>(null);
  const [diff, setDiff] = useState<GitPatchDiff | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [selectedFile, setSelectedFile] = useState<string | null>(null);
  const [layout, setLayout] = useState<"auto" | "unified" | "split">("auto");
  const [folded, setFolded] = useState<Record<string, boolean>>({});
  const [commitMessage, setCommitMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const { confirm, dialog } = useConfirmDelete();

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [nextStatus, nextDiff] = await Promise.all([
        repositoryForgeAPI.status(checkout),
        repositoryForgeAPI.workingDiff(checkout, scope, defaultBranch || undefined),
      ]);
      setStatus(nextStatus);
      setDiff(nextDiff);
      setSelectedFile((prev) =>
        prev && nextDiff.files.some((file) => file.path === prev) ? prev : null,
      );
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Couldn't load repository changes.");
    } finally {
      setLoading(false);
    }
  }, [checkout, scope, defaultBranch]);

  useEffect(() => {
    void load();
  }, [load]);

  const runGit = async (work: () => Promise<unknown>, successMessage: string) => {
    if (busy) return;
    setBusy(true);
    try {
      await work();
      notify({ message: successMessage });
      await load();
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Git operation failed.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  const handleCommit = async (push: boolean) => {
    if (!commitMessage.trim() || busy) return;
    setBusy(true);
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
      setBusy(false);
    }
  };

  const discardFile = async (path: string, untracked: boolean) => {
    const ok = await confirm({
      title: untracked ? "Delete untracked file?" : "Discard changes?",
      what: untracked
        ? `${path} will be permanently deleted.`
        : `Unstaged changes in ${path} will be discarded.`,
      confirmLabel: untracked ? "Delete" : "Discard",
    });
    if (!ok) return;
    await runGit(
      () => repositoryForgeAPI.discard(checkout, path, untracked),
      untracked ? `Deleted ${path}.` : `Discarded changes in ${path}.`,
    );
  };

  const statsByPath = useMemo(() => {
    const map = new Map<string, { added: number; removed: number }>();
    for (const file of diff?.files ?? []) {
      map.set(file.path, { added: file.added, removed: file.removed });
    }
    return map;
  }, [diff]);

  const q = query.trim().toLowerCase();
  const matchesQuery = (path: string) => !q || path.toLowerCase().includes(q);
  const staged = (status?.staged ?? []).filter((e) => matchesQuery(e.path));
  const unstaged = (status?.unstaged ?? []).filter((e) => matchesQuery(e.path));
  const untracked = (status?.untracked ?? []).filter((p) => matchesQuery(p));
  const filteredFiles = (diff?.files ?? []).filter((f) => matchesQuery(f.path));
  const shownFiles = selectedFile
    ? filteredFiles.filter((f) => f.path === selectedFile)
    : filteredFiles;
  const totalAdded = filteredFiles.reduce((sum, f) => sum + f.added, 0);
  const totalRemoved = filteredFiles.reduce((sum, f) => sum + f.removed, 0);

  return (
    <section aria-label="Diffs" className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <SplitPanes direction="horizontal" className="min-h-0 flex-1 overflow-hidden">
        <SplitPane defaultSize={30} minSize={22} maxSize={48} className="flex min-h-0 flex-col overflow-hidden">
          <div className="flex h-full min-h-0 flex-col overflow-hidden">
            <div className="flex shrink-0 flex-col gap-2 border-b border-charcoal-border p-3">
              <div className="flex items-center justify-between gap-2">
                <div className="flex min-w-0 items-center gap-1.5">
                  <GitBranch className="size-4 shrink-0 text-tone-violet" aria-hidden="true" />
                  <OverflowFadeText className="text-control font-medium text-cream-bright">
                    {status?.branch || defaultBranch || "HEAD"}
                  </OverflowFadeText>
                  {status?.ahead ? (
                    <Badge tone="green" className="shrink-0 font-mono tabular-nums">
                      {`↑${status.ahead}`}
                    </Badge>
                  ) : null}
                  {status?.behind ? (
                    <Badge tone="amber" className="shrink-0 font-mono tabular-nums">
                      {`↓${status.behind}`}
                    </Badge>
                  ) : null}
                </div>
                <div className="flex shrink-0 items-center gap-0.5">
                  <IconButton
                    label="Pull"
                    disabled={busy}
                    onClick={() => void runGit(() => repositoryForgeAPI.pull(checkout), "Pulled latest changes.")}
                  >
                    <ArrowDownToLine />
                  </IconButton>
                  <IconButton
                    label="Push"
                    disabled={busy}
                    onClick={() => void runGit(() => repositoryForgeAPI.push(checkout), "Pushed branch.")}
                  >
                    <Upload />
                  </IconButton>
                  {webUrl ? (
                    <IconButton label="Open repository on GitHub" onClick={() => void openExternalLink(webUrl)}>
                      <ExternalLink />
                    </IconButton>
                  ) : null}
                  <IconButton label="Refresh diffs" onClick={() => void load()}>
                    <RefreshCw />
                  </IconButton>
                </div>
              </div>

              <div className="flex items-center gap-1.5">
                <SearchField
                  framed
                  containerClassName="min-w-0 flex-1"
                  value={query}
                  onChange={(event) => setQuery(event.target.value)}
                  onClear={() => setQuery("")}
                  placeholder="Filter files"
                  aria-label="Filter files"
                />
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>
                    <Button variant="secondary" icon={Filter}>
                      {scopeLabels[scope]}
                    </Button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end">
                    <MenuRadioGroup
                      value={scope}
                      onValueChange={(value) => setScope(value as WorkingDiffScope)}
                    >
                      <MenuRadioItem value="all" label="Working tree" />
                      <MenuRadioItem value="staged" label="Staged" />
                      <MenuRadioItem value="unstaged" label="Unstaged" />
                      <MenuRadioItem value="base" label="Against base" />
                    </MenuRadioGroup>
                  </DropdownMenuContent>
                </DropdownMenu>
              </div>
            </div>

            <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto px-2 py-2">
              {loading && !diff ? (
                <PaneLoading inline label="Loading changes" />
              ) : error ? (
                <ErrorState
                  title="Couldn't load changes"
                  line={error}
                  action={{ label: "Try again", onClick: () => void load() }}
                />
              ) : scope === "base" ? (
                filteredFiles.length === 0 ? (
                  <div className="p-3">
                    <Text size="meta" tone="muted">
                      No commits ahead of {defaultBranch || "base"}.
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
                        {`All files (${filteredFiles.length})`}
                      </Text>
                    </Pressable>
                    {filteredFiles.map((file) => (
                      <Pressable
                        key={file.path}
                        wash="row"
                        selected={selectedFile === file.path}
                        onClick={() => setSelectedFile(file.path)}
                        className="flex items-center justify-between gap-2 rounded-lg px-2.5 py-1.5"
                      >
                        <div className="flex min-w-0 flex-1 items-center gap-2">
                          <FileNameIcon name={fileNameFromPath(file.path)} className="size-4" />
                          <OverflowFadeText className="min-w-0 flex-1 text-control">
                            <ToolPath path={file.path} />
                          </OverflowFadeText>
                        </div>
                        <span className="flex shrink-0 items-center gap-1 font-mono text-caption tabular-nums">
                          {file.added ? <span className="text-tone-green">+{file.added}</span> : null}
                          {file.removed ? <span className="text-tone-red">-{file.removed}</span> : null}
                        </span>
                      </Pressable>
                    ))}
                  </div>
                )
              ) : staged.length === 0 && unstaged.length === 0 && untracked.length === 0 ? (
                <div className="p-3">
                  <Text size="meta" tone="muted">
                    Working tree is clean.
                  </Text>
                </div>
              ) : (
                <div className="flex flex-col gap-3">
                  <Pressable
                    wash="row"
                    selected={selectedFile === null}
                    onClick={() => setSelectedFile(null)}
                    className="flex items-center justify-between gap-2 rounded-lg px-2.5 py-1.5"
                  >
                    <Text size="control" weight="medium">
                      {`All changes (${filteredFiles.length})`}
                    </Text>
                  </Pressable>

                  {staged.length > 0 ? (
                    <div className="flex flex-col gap-0.5">
                      <div className="flex items-center justify-between px-2 py-1">
                        <Text size="meta" weight="medium" tone="added">
                          {`Staged (${staged.length})`}
                        </Text>
                        <IconButton
                          label="Unstage all"
                          disabled={busy}
                          onClick={() => void runGit(() => repositoryForgeAPI.unstage(checkout, []), "Unstaged all files.")}
                        >
                          <Minus />
                        </IconButton>
                      </div>
                      {staged.map((entry) => {
                        const stats = statsByPath.get(entry.path);
                        return (
                          <div
                            key={`staged:${entry.path}`}
                            className="group/row relative flex items-center"
                          >
                            <Pressable
                              wash="row"
                              selected={selectedFile === entry.path}
                              onClick={() => setSelectedFile(entry.path)}
                              className="flex min-w-0 flex-1 items-center justify-between gap-2 rounded-lg px-2.5 py-1.5"
                            >
                              <div className="flex min-w-0 flex-1 items-center gap-2">
                                <FileNameIcon name={fileNameFromPath(entry.path)} className="size-4" />
                                <OverflowFadeText className="min-w-0 flex-1 text-control">
                                  <ToolPath path={entry.path} />
                                </OverflowFadeText>
                              </div>
                              <span className="flex shrink-0 items-center gap-1.5 font-mono text-caption tabular-nums">
                                {stats?.added ? (
                                  <span className="text-tone-green">+{stats.added}</span>
                                ) : null}
                                {stats?.removed ? (
                                  <span className="text-tone-red">-{stats.removed}</span>
                                ) : null}
                                <GitFileStatusBadge status={entry.status} />
                              </span>
                            </Pressable>
                            <RowTools reveal="hover">
                              <IconButton
                                label={`Unstage ${entry.path}`}
                                disabled={busy}
                                onClick={() =>
                                  void runGit(
                                    () => repositoryForgeAPI.unstage(checkout, [entry.path]),
                                    `Unstaged ${entry.path}.`,
                                  )
                                }
                              >
                                <Minus />
                              </IconButton>
                            </RowTools>
                          </div>
                        );
                      })}
                    </div>
                  ) : null}

                  {unstaged.length > 0 ? (
                    <div className="flex flex-col gap-0.5">
                      <div className="flex items-center justify-between px-2 py-1">
                        <Text size="meta" weight="medium" tone="changed">
                          {`Changes (${unstaged.length})`}
                        </Text>
                        <IconButton
                          label="Stage all"
                          disabled={busy}
                          onClick={() => void runGit(() => repositoryForgeAPI.stage(checkout, []), "Staged all changes.")}
                        >
                          <Plus />
                        </IconButton>
                      </div>
                      {unstaged.map((entry) => {
                        const stats = statsByPath.get(entry.path);
                        return (
                          <div
                            key={`unstaged:${entry.path}`}
                            className="group/row relative flex items-center"
                          >
                            <Pressable
                              wash="row"
                              selected={selectedFile === entry.path}
                              onClick={() => setSelectedFile(entry.path)}
                              className="flex min-w-0 flex-1 items-center justify-between gap-2 rounded-lg px-2.5 py-1.5"
                            >
                              <div className="flex min-w-0 flex-1 items-center gap-2">
                                <FileNameIcon name={fileNameFromPath(entry.path)} className="size-4" />
                                <OverflowFadeText className="min-w-0 flex-1 text-control">
                                  <ToolPath path={entry.path} />
                                </OverflowFadeText>
                              </div>
                              <span className="flex shrink-0 items-center gap-1.5 font-mono text-caption tabular-nums">
                                {stats?.added ? (
                                  <span className="text-tone-green">+{stats.added}</span>
                                ) : null}
                                {stats?.removed ? (
                                  <span className="text-tone-red">-{stats.removed}</span>
                                ) : null}
                                <GitFileStatusBadge status={entry.status} />
                              </span>
                            </Pressable>
                            <RowTools reveal="hover">
                              <IconButton
                                label={`Discard ${entry.path}`}
                                disabled={busy}
                                onClick={() => void discardFile(entry.path, false)}
                              >
                                <Undo2 />
                              </IconButton>
                              <IconButton
                                label={`Stage ${entry.path}`}
                                disabled={busy}
                                onClick={() =>
                                  void runGit(
                                    () => repositoryForgeAPI.stage(checkout, [entry.path]),
                                    `Staged ${entry.path}.`,
                                  )
                                }
                              >
                                <Plus />
                              </IconButton>
                            </RowTools>
                          </div>
                        );
                      })}
                    </div>
                  ) : null}

                  {untracked.length > 0 ? (
                    <div className="flex flex-col gap-0.5">
                      <div className="flex items-center justify-between px-2 py-1">
                        <Text size="meta" weight="medium" tone="muted">
                          {`Untracked (${untracked.length})`}
                        </Text>
                      </div>
                      {untracked.map((path) => (
                        <div key={`untracked:${path}`} className="group/row relative flex items-center">
                          <Pressable
                            wash="row"
                            selected={selectedFile === path}
                            onClick={() => setSelectedFile(path)}
                            className="flex min-w-0 flex-1 items-center justify-between gap-2 rounded-lg px-2.5 py-1.5"
                          >
                            <div className="flex min-w-0 flex-1 items-center gap-2">
                              <FileNameIcon name={fileNameFromPath(path)} className="size-4" />
                              <OverflowFadeText className="min-w-0 flex-1 text-control">
                                <ToolPath path={path} />
                              </OverflowFadeText>
                            </div>
                            <GitFileStatusBadge status="U" />
                          </Pressable>
                          <RowTools reveal="hover">
                            <IconButton
                              label={`Delete ${path}`}
                              disabled={busy}
                              onClick={() => void discardFile(path, true)}
                            >
                              <Undo2 />
                            </IconButton>
                            <IconButton
                              label={`Stage ${path}`}
                              disabled={busy}
                              onClick={() =>
                                void runGit(
                                  () => repositoryForgeAPI.stage(checkout, [path]),
                                  `Staged ${path}.`,
                                )
                              }
                            >
                              <Plus />
                            </IconButton>
                          </RowTools>
                        </div>
                      ))}
                    </div>
                  ) : null}
                </div>
              )}
            </div>

            <div className="flex shrink-0 flex-col gap-2 border-t border-charcoal-border p-3">
              <Textarea
                rows={2}
                aria-label="Commit message"
                placeholder="Commit message…"
                className="resize-none"
                value={commitMessage}
                disabled={busy}
                onChange={(event) => setCommitMessage(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
                    event.preventDefault();
                    void handleCommit(false);
                  }
                }}
              />
              <div className="flex items-center gap-1.5">
                <Button
                  variant="secondary"
                  className="flex-1"
                  disabled={busy || !commitMessage.trim()}
                  onClick={() => void handleCommit(false)}
                >
                  Commit
                </Button>
                <IconButton
                  label="Commit and push"
                  variant="primary"
                  disabled={busy || !commitMessage.trim()}
                  onClick={() => void handleCommit(true)}
                >
                  <Upload />
                </IconButton>
              </div>
            </div>
          </div>
        </SplitPane>

        <SplitHandle direction="horizontal" seam label="Resize file list" />

        <SplitPane className="flex min-h-0 flex-col overflow-hidden">
          <div className="flex h-full min-h-0 flex-col overflow-hidden">
            <FramedBar
              size="tools"
              start={
                <div className="flex items-center gap-2">
                  <Text size="meta" tone="muted">
                    {shownFiles.length === 1
                      ? "1 file changed"
                      : `${shownFiles.length} files changed`}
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
              {repoLabel ? (
                <Text size="meta" tone="muted" className="hidden sm:inline">
                  {repoLabel}
                </Text>
              ) : null}
              <div role="group" aria-label="Diff layout" className="flex items-center gap-0.5">
                <IconButton
                  label="Unified diff"
                  variant={layout === "unified" ? "secondary" : "quiet"}
                  aria-pressed={layout === "unified"}
                  onClick={() => setLayout("unified")}
                >
                  <AlignJustify />
                </IconButton>
                <IconButton
                  label="Split diff"
                  variant={layout === "split" || layout === "auto" ? "secondary" : "quiet"}
                  aria-pressed={layout === "split" || layout === "auto"}
                  onClick={() => setLayout("split")}
                >
                  <Columns2 />
                </IconButton>
              </div>
            </FramedBar>

            <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto">
              {loading && !diff ? (
                <PaneLoading label="Loading diff" />
              ) : shownFiles.length === 0 ? (
                <EmptyState
                  title="No changes to review"
                  line={
                    scope === "base"
                      ? `Your branch matches ${defaultBranch || "the default branch"}.`
                      : "Edit or stage files in your local checkout to inspect diffs and commit here."
                  }
                />
              ) : (
                shownFiles.map((file) => {
                  const open = !folded[file.path];
                  return (
                    <div
                      key={file.path}
                      className="border-b border-charcoal-border last:border-b-0"
                    >
                      <DiffFileHeader
                        path={file.path}
                        previousPath={file.previousPath ?? undefined}
                        leading={
                          <FileNameIcon name={fileNameFromPath(file.path)} className="size-4" />
                        }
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
                })
              )}
            </div>
          </div>
        </SplitPane>
      </SplitPanes>
      {dialog}
    </section>
  );
}
