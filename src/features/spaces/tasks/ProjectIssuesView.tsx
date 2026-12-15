import {
  ArrowUp,
  ArrowUpDown,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  Filter,
  Link2,
  ListPlus,
  Plus,
  RefreshCw,
  Tag,
  Users,
  X,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  EmptyState,
  ErrorState,
  Field,
  ForgeMark,
  IconButton,
  Input,
  MenuRadioGroup,
  MenuRadioItem,
  OverflowFadeText,
  PaneLoading,
  Pressable,
  SearchField,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Text,
  Textarea,
  notify,
} from "@misty/ui";
import { openExternalLink } from "@/shared/platform/open_external_link";
import {
  repositoryForgeAPI,
  type ForgeIssue,
} from "@/features/agents/project_repository";
import {
  ForgeLabelBadge,
  ForgeMarkdown,
  ForgeUserAvatar,
  IssueStateIcon,
  forgeKindFromUrl,
  forgeLabelName,
  relativeTime,
} from "./forge_visuals";

type IssueStateFilter = "open" | "closed" | "all";
type IssueSort = "newest" | "updated" | "oldest";

function isClosed(state: string): boolean {
  return state.toLowerCase() === "closed";
}

export function ProjectIssuesView({
  checkout,
  repoLabel,
  webUrl,
  onCreateTask,
}: {
  checkout: string;
  repoLabel: string;
  webUrl: string | null;
  onCreateTask(issue: ForgeIssue): Promise<void>;
}) {
  const forge = forgeKindFromUrl(webUrl);
  const [stateFilter, setStateFilter] = useState<IssueStateFilter>("open");
  const [sort, setSort] = useState<IssueSort>("newest");
  const [labelFilter, setLabelFilter] = useState<string>("all");
  const [query, setQuery] = useState("");
  const [issues, setIssues] = useState<ForgeIssue[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [openTabs, setOpenTabs] = useState<number[]>([]);
  const [activeNumber, setActiveNumber] = useState<number | null>(null);
  const [descOpen, setDescOpen] = useState(true);
  const [activityOpen, setActivityOpen] = useState(true);
  const [commentText, setCommentText] = useState("");
  const [commenting, setCommenting] = useState(false);
  const [updatingState, setUpdatingState] = useState(false);
  const [creatingIssue, setCreatingIssue] = useState(false);
  const [newTitle, setNewTitle] = useState("");
  const [newBody, setNewBody] = useState("");
  const [newLabels, setNewLabels] = useState("");
  const [submittingIssue, setSubmittingIssue] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const list = await repositoryForgeAPI.issues(checkout, stateFilter);
      setIssues(list);
      setActiveNumber((prev) => {
        if (prev && list.some((item) => item.number === prev)) return prev;
        const first = list[0]?.number ?? null;
        if (first !== null) {
          setOpenTabs((tabs) => (tabs.includes(first) ? tabs : [...tabs, first]));
        }
        return first;
      });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Couldn't load issues.");
    } finally {
      setLoading(false);
    }
  }, [checkout, stateFilter]);

  useEffect(() => {
    void load();
  }, [load]);

  const allLabels = useMemo(() => {
    const map = new Map<string, string | undefined>();
    for (const issue of issues) {
      for (const label of issue.labels) {
        if (!map.has(label) || !map.get(label)) {
          map.set(label, issue.labelColors?.[label]);
        }
      }
    }
    return [...map.entries()].sort((a, b) => a[0].localeCompare(b[0]));
  }, [issues]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = issues.filter((item) => {
      if (labelFilter !== "all" && !item.labels.includes(labelFilter)) return false;
      if (!q) return true;
      return (
        item.title.toLowerCase().includes(q) ||
        String(item.number).includes(q) ||
        item.author.toLowerCase().includes(q) ||
        item.labels.some((label) => label.toLowerCase().includes(q)) ||
        (item.body ?? "").toLowerCase().includes(q)
      );
    });
    return [...list].sort((a, b) => {
      if (sort === "oldest") return a.number - b.number;
      if (sort === "updated") {
        const ta = Date.parse(a.updatedAt || a.createdAt || "") || 0;
        const tb = Date.parse(b.updatedAt || b.createdAt || "") || 0;
        return tb - ta || b.number - a.number;
      }
      return b.number - a.number;
    });
  }, [issues, labelFilter, query, sort]);

  const selectIssue = (number: number) => {
    setActiveNumber(number);
    setOpenTabs((tabs) => (tabs.includes(number) ? tabs : [...tabs, number]));
    setCommentText("");
  };

  const closeTab = (number: number) => {
    setOpenTabs((tabs) => {
      const next = tabs.filter((n) => n !== number);
      if (activeNumber === number) {
        setActiveNumber(next[next.length - 1] ?? null);
      }
      return next;
    });
  };

  const activeIssue =
    issues.find((item) => item.number === activeNumber) ?? filtered[0] ?? null;

  const submitComment = async () => {
    if (!activeIssue || !commentText.trim() || commenting) return;
    setCommenting(true);
    try {
      await repositoryForgeAPI.commentIssue(checkout, activeIssue.number, commentText.trim());
      setCommentText("");
      notify({ message: `Comment posted to #${activeIssue.number}.` });
      await load();
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn't post comment.",
        tone: "error",
      });
    } finally {
      setCommenting(false);
    }
  };

  const toggleIssueState = async (next: "open" | "closed") => {
    if (!activeIssue || updatingState) return;
    setUpdatingState(true);
    try {
      await repositoryForgeAPI.setIssueState(checkout, activeIssue.number, next);
      notify({
        message:
          next === "closed"
            ? `Closed #${activeIssue.number}.`
            : `Reopened #${activeIssue.number}.`,
      });
      await load();
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn't update issue state.",
        tone: "error",
      });
    } finally {
      setUpdatingState(false);
    }
  };

  const submitNewIssue = async () => {
    if (!newTitle.trim() || submittingIssue) return;
    setSubmittingIssue(true);
    try {
      const labels = newLabels
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean);
      await repositoryForgeAPI.createIssue(checkout, newTitle.trim(), newBody.trim(), labels);
      setNewTitle("");
      setNewBody("");
      setNewLabels("");
      setCreatingIssue(false);
      notify({ message: "Issue created." });
      await load();
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn't create issue.",
        tone: "error",
      });
    } finally {
      setSubmittingIssue(false);
    }
  };

  const visibleTabs = openTabs.filter((num) => issues.some((item) => item.number === num));

  return (
    <section aria-label="Issues" className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <SplitPanes direction="horizontal" className="min-h-0 flex-1 overflow-hidden">
        <SplitPane defaultSize={36} minSize={24} maxSize={52} className="flex min-h-0 flex-col overflow-hidden">
          <div className="flex h-full min-h-0 flex-col overflow-hidden">
            <div className="flex shrink-0 flex-col gap-2 border-b border-charcoal-border p-3">
              <SearchField
                framed
                containerClassName="w-full"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                onClear={() => setQuery("")}
                placeholder="Search issues"
                aria-label="Search issues"
              />
              <div className="flex items-center justify-between gap-1.5">
                <div className="flex items-center gap-1.5">
                  <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                      <Button variant="secondary" icon={ArrowUpDown}>
                        Sort
                      </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="start">
                      <MenuRadioGroup
                        value={sort}
                        onValueChange={(value) => setSort(value as IssueSort)}
                      >
                        <MenuRadioItem value="newest" label="Newest" />
                        <MenuRadioItem value="updated" label="Recently updated" />
                        <MenuRadioItem value="oldest" label="Oldest" />
                      </MenuRadioGroup>
                    </DropdownMenuContent>
                  </DropdownMenu>

                  <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                      <Button variant="secondary" icon={Filter} iconEnd={ChevronDown}>
                        {stateFilter === "open"
                          ? "Open"
                          : stateFilter === "closed"
                            ? "Closed"
                            : "All"}
                      </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="start">
                      <MenuRadioGroup
                        value={stateFilter}
                        onValueChange={(value) => setStateFilter(value as IssueStateFilter)}
                      >
                        <MenuRadioItem value="open" label="Open" />
                        <MenuRadioItem value="closed" label="Closed" />
                        <MenuRadioItem value="all" label="All" />
                      </MenuRadioGroup>
                    </DropdownMenuContent>
                  </DropdownMenu>

                  {allLabels.length > 0 ? (
                    <DropdownMenu>
                      <DropdownMenuTrigger asChild>
                        <IconButton
                          label={labelFilter === "all" ? "Filter by label" : `Label: ${labelFilter}`}
                          variant={labelFilter === "all" ? "secondary" : "primary"}
                        >
                          <Tag />
                        </IconButton>
                      </DropdownMenuTrigger>
                      <DropdownMenuContent align="start">
                        <MenuRadioGroup value={labelFilter} onValueChange={setLabelFilter}>
                          <MenuRadioItem value="all" label="All labels" />
                          {allLabels.map(([label]) => (
                            <MenuRadioItem key={label} value={label} label={label} />
                          ))}
                        </MenuRadioGroup>
                      </DropdownMenuContent>
                    </DropdownMenu>
                  ) : null}
                </div>

                <div className="flex items-center gap-1">
                  <IconButton variant="secondary" label="New issue" onClick={() => setCreatingIssue(true)}>
                    <Plus />
                  </IconButton>
                  <IconButton variant="secondary" label="Refresh issues" onClick={() => void load()}>
                    <RefreshCw />
                  </IconButton>
                </div>
              </div>
            </div>

            <div className="flex shrink-0 items-center justify-between gap-2 px-3.5 py-2 text-meta text-cream-muted">
              <div className="flex min-w-0 flex-1 items-center gap-2">
                <ForgeMark kind={forge} className="text-cream" />
                <OverflowFadeText className="min-w-0 flex-1">
                  {repoLabel ? `${forgeLabelName(forge)} · ${repoLabel}` : forgeLabelName(forge)}
                </OverflowFadeText>
              </div>
              <Text size="caption" tone="muted" className="shrink-0">
                {filtered.length === 1 ? "1 issue" : `${filtered.length} issues`}
              </Text>
            </div>

            <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto px-2 pb-2">
              {loading ? (
                <PaneLoading inline label="Loading issues" />
              ) : error ? (
                <ErrorState
                  title="Couldn't load issues"
                  line={error}
                  action={{ label: "Try again", onClick: () => void load() }}
                />
              ) : filtered.length === 0 ? (
                <EmptyState
                  title={query ? "No matching issues" : "No issues"}
                  line={
                    query
                      ? "Try clearing your search or label filter."
                      : "Create a new issue or switch the filter to All."
                  }
                />
              ) : (
                <div className="flex flex-col gap-0.5">
                  {filtered.map((issue) => {
                    const selected = activeIssue?.number === issue.number;
                    const stamp = relativeTime(issue.updatedAt || issue.createdAt);
                    return (
                      <Pressable
                        key={issue.number}
                        wash="row"
                        selected={selected}
                        onClick={() => selectIssue(issue.number)}
                        className="flex flex-col gap-1.5 rounded-lg px-2.5 py-2 text-left"
                      >
                        <div className="flex items-center gap-2">
                          <IssueStateIcon state={issue.state} />
                          <Text size="meta" tone="muted" className="shrink-0 tabular-nums">
                            {`#${issue.number}`}
                          </Text>
                          <OverflowFadeText className="min-w-0 flex-1 text-control font-medium text-cream-bright">
                            {issue.title}
                          </OverflowFadeText>
                        </div>
                        <div className="flex items-center justify-between gap-2 pl-6">
                          <div className="flex min-w-0 flex-1 items-center gap-1.5 overflow-hidden">
                            <ForgeUserAvatar login={issue.author} forge={forge} size="glyph" />
                            <OverflowFadeText className="min-w-0 shrink text-meta text-cream-muted">
                              {issue.author || "unknown"}
                            </OverflowFadeText>
                            {issue.labels.slice(0, 2).map((label) => (
                              <ForgeLabelBadge
                                key={label}
                                name={label}
                                color={issue.labelColors?.[label]}
                                className="shrink-0"
                              />
                            ))}
                            {issue.labels.length > 2 ? (
                              <Text size="caption" tone="muted" className="shrink-0">
                                {`+${issue.labels.length - 2}`}
                              </Text>
                            ) : null}
                          </div>
                          {stamp ? (
                            <Text size="caption" tone="muted" className="shrink-0 tabular-nums">
                              {stamp}
                            </Text>
                          ) : null}
                        </div>
                      </Pressable>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        </SplitPane>

        <SplitHandle direction="horizontal" seam label="Resize issues list" />

        <SplitPane className="flex min-h-0 flex-col overflow-hidden">
          {activeIssue ? (
            <div className="flex h-full min-h-0 flex-col overflow-hidden">
              {visibleTabs.length > 0 ? (
                <div className="flex shrink-0 items-center gap-1 overflow-x-auto border-b border-charcoal-border px-3 py-1.5">
                  {visibleTabs.map((num) => {
                    const tabIssue = issues.find((item) => item.number === num);
                    if (!tabIssue) return null;
                    const current = activeIssue.number === num;
                    return (
                      <div
                        key={num}
                        className={`group flex items-center gap-1.5 rounded-lg border px-2 py-1 ${
                          current
                            ? "border-charcoal-border-strong bg-control-hover text-cream-bright"
                            : "border-transparent text-cream-muted hover:bg-row-hover"
                        }`}
                      >
                        <button
                          type="button"
                          onClick={() => selectIssue(num)}
                          className="flex items-center gap-1.5 text-meta font-medium tabular-nums"
                        >
                          <IssueStateIcon state={tabIssue.state} />
                          <span>{`#${num}`}</span>
                        </button>
                        {visibleTabs.length > 1 ? (
                          <button
                            type="button"
                            aria-label={`Close #${num}`}
                            onClick={() => closeTab(num)}
                            className="rounded p-0.5 text-cream-muted opacity-0 hover:text-cream-bright group-hover:opacity-100"
                          >
                            <X className="size-3" />
                          </button>
                        ) : null}
                      </div>
                    );
                  })}
                </div>
              ) : null}

              <div className="misty-scrollbar-stable flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto px-6 py-4">
                <div className="flex items-center justify-between gap-3">
                  <button
                    type="button"
                    onClick={() => activeIssue.url && void openExternalLink(activeIssue.url)}
                    className="inline-flex min-w-0 items-center gap-1.5 text-meta hover:underline"
                  >
                    {repoLabel ? (
                      <OverflowFadeText className="text-cream-muted">{repoLabel}</OverflowFadeText>
                    ) : null}
                    <span
                      className={`inline-flex shrink-0 items-center gap-1 font-medium tabular-nums ${
                        isClosed(activeIssue.state) ? "text-tone-violet" : "text-tone-green"
                      }`}
                    >
                      <span>{`#${activeIssue.number}`}</span>
                      {activeIssue.url ? <ExternalLink className="size-3.5 shrink-0" /> : null}
                    </span>
                  </button>

                  <div className="flex shrink-0 items-center gap-1">
                    <DropdownMenu>
                      <DropdownMenuTrigger asChild>
                        <Button
                          variant="secondary"
                          disabled={updatingState}
                          icon={<IssueStateIcon state={activeIssue.state} />}
                          iconEnd={ChevronDown}
                        >
                          {isClosed(activeIssue.state) ? "Closed" : "Open"}
                        </Button>
                      </DropdownMenuTrigger>
                      <DropdownMenuContent align="end">
                        <MenuRadioGroup
                          value={isClosed(activeIssue.state) ? "closed" : "open"}
                          onValueChange={(value) =>
                            void toggleIssueState(value as "open" | "closed")
                          }
                        >
                          <MenuRadioItem value="open" label="Open" />
                          <MenuRadioItem value="closed" label="Closed" />
                        </MenuRadioGroup>
                      </DropdownMenuContent>
                    </DropdownMenu>

                    <IconButton
                      label="Create Misty task from issue"
                      onClick={() => void onCreateTask(activeIssue)}
                    >
                      <ListPlus />
                    </IconButton>

                    {activeIssue.url ? (
                      <IconButton
                        label="Copy issue link"
                        onClick={() => {
                          void navigator.clipboard?.writeText(activeIssue.url);
                          notify({ message: "Copied issue link." });
                        }}
                      >
                        <Link2 />
                      </IconButton>
                    ) : null}

                    <IconButton label="Refresh issue" onClick={() => void load()}>
                      <RefreshCw />
                    </IconButton>
                  </div>
                </div>

                <div className="flex flex-col gap-2">
                  <Text size="title" weight="semibold" tone="bright" wrap>
                    {activeIssue.title}
                  </Text>
                  <div className="flex items-center gap-2 text-meta text-cream-muted">
                    <ForgeUserAvatar login={activeIssue.author} forge={forge} size="xs" />
                    <Text size="meta" weight="medium" tone="bright">
                      {activeIssue.author || "unknown"}
                    </Text>
                    {activeIssue.createdAt ? (
                      <Text size="meta" tone="muted">
                        {`opened ${relativeTime(activeIssue.createdAt)}`}
                      </Text>
                    ) : null}
                  </div>
                </div>

                <div className="grid grid-cols-[110px_minmax(0,1fr)] items-center gap-y-2.5 text-meta">
                  <div className="flex items-center gap-1.5 text-cream-muted">
                    <Tag className="size-3.5 shrink-0" aria-hidden="true" />
                    <span>Labels</span>
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5">
                    {activeIssue.labels.length > 0 ? (
                      activeIssue.labels.map((label) => (
                        <ForgeLabelBadge
                          key={label}
                          name={label}
                          color={activeIssue.labelColors?.[label]}
                        />
                      ))
                    ) : (
                      <Text size="meta" tone="muted">
                        None
                      </Text>
                    )}
                  </div>

                  <div className="flex items-center gap-1.5 text-cream-muted">
                    <Users className="size-3.5 shrink-0" aria-hidden="true" />
                    <span>Assignees</span>
                  </div>
                  <div className="flex flex-wrap items-center gap-2">
                    {(activeIssue.assignees?.length ?? 0) > 0 ? (
                      activeIssue.assignees!.map((assignee) => (
                        <span key={assignee} className="inline-flex items-center gap-1.5 text-cream">
                          <ForgeUserAvatar login={assignee} forge={forge} size="glyph" />
                          <span>{assignee}</span>
                        </span>
                      ))
                    ) : (
                      <Text size="meta" tone="muted">
                        None
                      </Text>
                    )}
                  </div>
                </div>

                <div className="flex flex-col gap-2">
                  <button
                    type="button"
                    onClick={() => setDescOpen((v) => !v)}
                    className="inline-flex w-fit items-center gap-1 text-meta font-medium text-cream-muted hover:text-cream"
                  >
                    <span>Description</span>
                    {descOpen ? (
                      <ChevronDown className="size-3.5" />
                    ) : (
                      <ChevronRight className="size-3.5" />
                    )}
                  </button>
                  {descOpen ? (
                    activeIssue.body?.trim() ? (
                      <ForgeMarkdown text={activeIssue.body} />
                    ) : (
                      <Text size="meta" tone="muted">
                        No description provided.
                      </Text>
                    )
                  ) : null}
                </div>

                <div className="flex flex-col gap-3">
                  <button
                    type="button"
                    onClick={() => setActivityOpen((v) => !v)}
                    className="inline-flex w-fit items-center gap-1 text-meta font-medium text-cream-muted hover:text-cream"
                  >
                    <span>
                      {activeIssue.comments?.length
                        ? `Activity (${activeIssue.comments.length})`
                        : "Activity"}
                    </span>
                    {activityOpen ? (
                      <ChevronDown className="size-3.5" />
                    ) : (
                      <ChevronRight className="size-3.5" />
                    )}
                  </button>
                  {activityOpen ? (
                    (activeIssue.comments?.length ?? 0) > 0 ? (
                      <div className="flex flex-col gap-3">
                        {activeIssue.comments!.map((comment) => (
                          <div
                            key={comment.id}
                            className="flex flex-col gap-2 rounded-xl border border-charcoal-border bg-row-hover p-3"
                          >
                            <div className="flex items-center gap-2 text-meta">
                              <ForgeUserAvatar login={comment.author} forge={forge} size="xs" />
                              <Text size="meta" weight="medium" tone="bright">
                                {comment.author}
                              </Text>
                              {comment.createdAt ? (
                                <Text size="caption" tone="muted">
                                  {relativeTime(comment.createdAt)}
                                </Text>
                              ) : null}
                            </div>
                            <div className="pl-7">
                              <ForgeMarkdown text={comment.body} />
                            </div>
                          </div>
                        ))}
                      </div>
                    ) : (
                      <Text size="meta" tone="muted">
                        No comments yet.
                      </Text>
                    )
                  ) : null}
                </div>
              </div>

              <div className="shrink-0 p-4 pt-2">
                <div className="flex flex-col gap-2 rounded-xl border border-charcoal-border-strong bg-charcoal-card p-2.5">
                  <Textarea
                    rows={2}
                    aria-label="Leave a comment"
                    placeholder="Leave a comment"
                    className="resize-none border-0 bg-transparent p-1 focus-visible:ring-0"
                    value={commentText}
                    disabled={commenting}
                    onChange={(event) => setCommentText(event.target.value)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
                        event.preventDefault();
                        void submitComment();
                      }
                    }}
                  />
                  <div className="flex items-center justify-end">
                    <IconButton
                      label="Post comment"
                      variant={commentText.trim() ? "primary" : "secondary"}
                      disabled={commenting || !commentText.trim()}
                      onClick={() => void submitComment()}
                    >
                      <ArrowUp />
                    </IconButton>
                  </div>
                </div>
              </div>
            </div>
          ) : (
            <EmptyState
              title="Select an issue"
              line={
                webUrl
                  ? `Choose an issue from ${repoLabel || "this repository"} to view its description, labels, and comments.`
                  : "Choose an issue from the list."
              }
              action={
                webUrl
                  ? { label: "Open on GitHub", onClick: () => void openExternalLink(`${webUrl}/issues`) }
                  : undefined
              }
            />
          )}
        </SplitPane>
      </SplitPanes>

      <Dialog open={creatingIssue} onOpenChange={(open) => !submittingIssue && setCreatingIssue(open)}>
        <DialogContent size="md">
          <DialogHeader>
            <DialogTitle>{repoLabel ? `New issue in ${repoLabel}` : "New issue"}</DialogTitle>
          </DialogHeader>
          <DialogBody className="grid gap-3">
            <Field label="Title">
              <Input
                autoFocus
                placeholder="Issue title"
                value={newTitle}
                disabled={submittingIssue}
                onChange={(event) => setNewTitle(event.target.value)}
              />
            </Field>
            <Field label="Description">
              <Textarea
                rows={4}
                placeholder="Describe the issue…"
                value={newBody}
                disabled={submittingIssue}
                onChange={(event) => setNewBody(event.target.value)}
              />
            </Field>
            <Field label="Labels (comma-separated, optional)">
              <Input
                placeholder="bug, enhancement"
                value={newLabels}
                disabled={submittingIssue}
                onChange={(event) => setNewLabels(event.target.value)}
              />
            </Field>
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" disabled={submittingIssue} onClick={() => setCreatingIssue(false)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              disabled={submittingIssue || !newTitle.trim()}
              onClick={() => void submitNewIssue()}
            >
              Create issue
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </section>
  );
}
