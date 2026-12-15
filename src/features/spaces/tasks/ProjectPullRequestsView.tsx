import {
  AlignJustify,
  ArrowUp,
  ArrowUpDown,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Clock,
  Columns2,
  ExternalLink,
  FileDiff,
  Filter,
  GitBranch,
  GitMerge,
  GitPullRequest,
  Link2,
  Plus,
  RefreshCw,
  Tag,
  X,
  XCircle,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DiffFileHeader,
  DiffView,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  EmptyState,
  ErrorState,
  Field,
  ForgeMark,
  FramedBar,
  IconButton,
  Input,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  OverflowFadeText,
  PaneLoading,
  Pressable,
  RowGroup,
  SearchField,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Switch,
  Text,
  Textarea,
  notify,
  type ItemTone,
} from "@misty/ui";
import { FileNameIcon } from "@/features/files/picker/FileNameIcon";
import { openExternalLink } from "@/shared/platform/open_external_link";
import {
  repositoryForgeAPI,
  type ForgePullRequest,
  type GitPatchDiff,
} from "@/features/agents/project_repository";
import {
  ForgeLabelBadge,
  ForgeMarkdown,
  ForgeUserAvatar,
  PrStateIcon,
  forgeKindFromUrl,
  forgeLabelName,
  relativeTime,
} from "./forge_visuals";

type PrStateFilter = "open" | "merged" | "closed" | "all";
type PrSort = "newest" | "updated" | "oldest";
type PrDetailTab = "overview" | "files";

function fileNameFromPath(path: string): string {
  const cut = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return cut >= 0 ? path.slice(cut + 1) : path;
}

function reviewBadge(decision?: string | null): { label: string; tone: ItemTone } | null {
  if (!decision) return null;
  if (decision === "APPROVED") return { label: "Approved", tone: "green" };
  if (decision === "CHANGES_REQUESTED") return { label: "Changes requested", tone: "red" };
  if (decision === "REVIEW_REQUIRED") return { label: "Review required", tone: "amber" };
  return { label: decision.replace(/_/g, " "), tone: "blue" };
}

function prStateTone(pr: ForgePullRequest): ItemTone | undefined {
  const state = pr.state.toLowerCase();
  if (state === "merged") return "violet";
  if (state === "closed") return "red";
  if (pr.isDraft) return undefined;
  return "green";
}

function prAccentTextClass(pr: ForgePullRequest): string {
  const state = pr.state.toLowerCase();
  if (state === "merged") return "text-tone-violet";
  if (state === "closed") return "text-tone-red";
  if (pr.isDraft) return "text-cream-muted";
  return "text-tone-green";
}

export function ProjectPullRequestsView({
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
  const forge = forgeKindFromUrl(webUrl);
  const [stateFilter, setStateFilter] = useState<PrStateFilter>("open");
  const [sort, setSort] = useState<PrSort>("newest");
  const [query, setQuery] = useState("");
  const [prs, setPrs] = useState<ForgePullRequest[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [openTabs, setOpenTabs] = useState<number[]>([]);
  const [activeNumber, setActiveNumber] = useState<number | null>(null);
  const [detailTab, setDetailTab] = useState<PrDetailTab>("overview");
  const [prDiff, setPrDiff] = useState<GitPatchDiff | null>(null);
  const [prDiffLoading, setPrDiffLoading] = useState(false);
  const [prDiffError, setPrDiffError] = useState<string | null>(null);
  const [diffLayout, setDiffLayout] = useState<"auto" | "unified" | "split">("auto");
  const [foldedFiles, setFoldedFiles] = useState<Record<string, boolean>>({});
  const [descOpen, setDescOpen] = useState(true);
  const [checksOpen, setChecksOpen] = useState(true);
  const [activityOpen, setActivityOpen] = useState(true);
  const [commentText, setCommentText] = useState("");
  const [commenting, setCommenting] = useState(false);
  const [actionBusy, setActionBusy] = useState(false);
  const [reviewDialog, setReviewDialog] = useState<"approve" | "request-changes" | null>(null);
  const [reviewBody, setReviewBody] = useState("");
  const [creatingPr, setCreatingPr] = useState(false);
  const [newTitle, setNewTitle] = useState("");
  const [newBody, setNewBody] = useState("");
  const [newBase, setNewBase] = useState(defaultBranch);
  const [newDraft, setNewDraft] = useState(false);
  const [submittingPr, setSubmittingPr] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const list = await repositoryForgeAPI.pullRequests(checkout, stateFilter);
      setPrs(list);
      setActiveNumber((prev) => {
        if (prev && list.some((item) => item.number === prev)) return prev;
        const first = list[0]?.number ?? null;
        if (first !== null) {
          setOpenTabs((tabs) => (tabs.includes(first) ? tabs : [...tabs, first]));
        }
        return first;
      });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Couldn't load pull requests.");
    } finally {
      setLoading(false);
    }
  }, [checkout, stateFilter]);

  useEffect(() => {
    void load();
  }, [load]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = prs.filter((item) => {
      if (!q) return true;
      return (
        item.title.toLowerCase().includes(q) ||
        String(item.number).includes(q) ||
        item.headRef.toLowerCase().includes(q) ||
        item.baseRef.toLowerCase().includes(q) ||
        item.author.toLowerCase().includes(q)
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
  }, [prs, query, sort]);

  const activePr = prs.find((item) => item.number === activeNumber) ?? filtered[0] ?? null;

  useEffect(() => {
    if (detailTab !== "files" || !activePr) {
      return;
    }
    let cancelled = false;
    setPrDiffLoading(true);
    setPrDiffError(null);
    setFoldedFiles({});
    void repositoryForgeAPI
      .pullRequestDiff(checkout, activePr.number)
      .then((result) => {
        if (!cancelled) setPrDiff(result);
      })
      .catch((cause) => {
        if (!cancelled) {
          setPrDiff(null);
          setPrDiffError(cause instanceof Error ? cause.message : "Couldn't load PR diff.");
        }
      })
      .finally(() => {
        if (!cancelled) setPrDiffLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [checkout, detailTab, activePr?.number]);

  const selectPr = (number: number) => {
    setActiveNumber(number);
    setOpenTabs((tabs) => (tabs.includes(number) ? tabs : [...tabs, number]));
    setCommentText("");
    setPrDiff(null);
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

  const submitComment = async () => {
    if (!activePr || !commentText.trim() || commenting) return;
    setCommenting(true);
    try {
      await repositoryForgeAPI.commentPullRequest(checkout, activePr.number, commentText.trim());
      setCommentText("");
      notify({ message: `Comment posted to #${activePr.number}.` });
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

  const checkoutBranch = async () => {
    if (!activePr || actionBusy) return;
    setActionBusy(true);
    try {
      await repositoryForgeAPI.checkoutPullRequest(checkout, activePr.number);
      notify({ message: `Checked out ${activePr.headRef}.` });
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn't check out branch.",
        tone: "error",
      });
    } finally {
      setActionBusy(false);
    }
  };

  const mergePr = async () => {
    if (!activePr || actionBusy) return;
    setActionBusy(true);
    try {
      await repositoryForgeAPI.mergePullRequest(checkout, activePr.number, false);
      notify({ message: `Merged #${activePr.number}.` });
      await load();
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Merge failed.",
        tone: "error",
      });
    } finally {
      setActionBusy(false);
    }
  };

  const submitReview = async () => {
    if (!activePr || !reviewDialog || actionBusy) return;
    if (reviewDialog === "request-changes" && !reviewBody.trim()) return;
    setActionBusy(true);
    try {
      await repositoryForgeAPI.reviewPullRequest(
        checkout,
        activePr.number,
        reviewDialog,
        reviewBody.trim(),
      );
      setReviewBody("");
      setReviewDialog(null);
      notify({
        message:
          reviewDialog === "approve"
            ? `Approved #${activePr.number}.`
            : `Requested changes on #${activePr.number}.`,
      });
      await load();
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Review failed.",
        tone: "error",
      });
    } finally {
      setActionBusy(false);
    }
  };

  const submitNewPr = async () => {
    if (!newTitle.trim() || submittingPr) return;
    setSubmittingPr(true);
    try {
      await repositoryForgeAPI.createPullRequest(
        checkout,
        newTitle.trim(),
        newBody.trim(),
        newBase.trim() || undefined,
        newDraft,
      );
      setNewTitle("");
      setNewBody("");
      setNewDraft(false);
      setCreatingPr(false);
      notify({ message: "Pull request created." });
      await load();
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn't create pull request.",
        tone: "error",
      });
    } finally {
      setSubmittingPr(false);
    }
  };

  const visibleTabs = openTabs.filter((num) => prs.some((item) => item.number === num));
  const review = activePr ? reviewBadge(activePr.reviewDecision) : null;

  return (
    <section aria-label="Pull requests" className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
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
                placeholder="Search pull requests"
                aria-label="Search pull requests"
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
                        onValueChange={(value) => setSort(value as PrSort)}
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
                          : stateFilter === "merged"
                            ? "Merged"
                            : stateFilter === "closed"
                              ? "Closed"
                              : "All"}
                      </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="start">
                      <MenuRadioGroup
                        value={stateFilter}
                        onValueChange={(value) => setStateFilter(value as PrStateFilter)}
                      >
                        <MenuRadioItem value="open" label="Open" />
                        <MenuRadioItem value="merged" label="Merged" />
                        <MenuRadioItem value="closed" label="Closed" />
                        <MenuRadioItem value="all" label="All" />
                      </MenuRadioGroup>
                    </DropdownMenuContent>
                  </DropdownMenu>
                </div>

                <div className="flex items-center gap-1">
                  <IconButton variant="secondary" label="New pull request" onClick={() => setCreatingPr(true)}>
                    <Plus />
                  </IconButton>
                  <IconButton variant="secondary" label="Refresh pull requests" onClick={() => void load()}>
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
                {filtered.length === 1 ? "1 PR" : `${filtered.length} PRs`}
              </Text>
            </div>

            <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto px-2 pb-2">
              {loading ? (
                <PaneLoading inline label="Loading pull requests" />
              ) : error ? (
                <ErrorState
                  title="Couldn't load pull requests"
                  line={error}
                  action={{ label: "Try again", onClick: () => void load() }}
                />
              ) : filtered.length === 0 ? (
                <EmptyState
                  title={query ? "No matching pull requests" : "No pull requests"}
                  line={
                    query
                      ? "Try clearing your search filter."
                      : "Create a pull request from your current branch or switch the filter."
                  }
                />
              ) : (
                <div className="flex flex-col gap-0.5">
                  {filtered.map((pr) => {
                    const selected = activePr?.number === pr.number;
                    const stamp = relativeTime(pr.updatedAt || pr.createdAt);
                    const totalChecks = pr.checks?.length ?? 0;
                    const passedChecks = (pr.checks ?? []).filter((c) => c.status === "pass").length;
                    const failedChecks = (pr.checks ?? []).filter((c) => c.status === "fail").length;
                    const checkTone: ItemTone =
                      failedChecks > 0 ? "red" : passedChecks === totalChecks ? "green" : "amber";
                    return (
                      <Pressable
                        key={pr.number}
                        wash="row"
                        selected={selected}
                        onClick={() => selectPr(pr.number)}
                        className="flex flex-col gap-1.5 rounded-lg px-2.5 py-2 text-left"
                      >
                        <div className="flex items-center gap-2">
                          <PrStateIcon state={pr.state} isDraft={pr.isDraft} />
                          <Text size="meta" tone="muted" className="shrink-0 tabular-nums">
                            {`#${pr.number}`}
                          </Text>
                          <OverflowFadeText className="min-w-0 flex-1 text-control font-medium text-cream-bright">
                            {pr.title}
                          </OverflowFadeText>
                        </div>
                        <div className="flex items-center justify-between gap-2 pl-6">
                          <div className="flex min-w-0 flex-1 items-center gap-1.5 overflow-hidden">
                            <ForgeUserAvatar login={pr.author} forge={forge} size="glyph" />
                            <OverflowFadeText className="min-w-0 shrink text-meta text-cream-muted">
                              {`${pr.author || "unknown"} · ${pr.headRef}`}
                            </OverflowFadeText>
                          </div>
                          <div className="flex shrink-0 items-center gap-1.5">
                            {totalChecks > 0 ? (
                              <Badge tone={checkTone} className="tabular-nums">
                                {`${passedChecks}/${totalChecks}`}
                              </Badge>
                            ) : null}
                            {stamp ? (
                              <Text size="caption" tone="muted" className="tabular-nums">
                                {stamp}
                              </Text>
                            ) : null}
                          </div>
                        </div>
                      </Pressable>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        </SplitPane>

        <SplitHandle direction="horizontal" seam label="Resize pull requests list" />

        <SplitPane className="flex min-h-0 flex-col overflow-hidden">
          {activePr ? (
            <div className="flex h-full min-h-0 flex-col overflow-hidden">
              {visibleTabs.length > 0 ? (
                <div className="flex shrink-0 items-center justify-between gap-2 border-b border-charcoal-border px-3 py-1.5">
                  <div className="flex min-w-0 items-center gap-1 overflow-x-auto">
                    {visibleTabs.map((num) => {
                      const tabPr = prs.find((item) => item.number === num);
                      if (!tabPr) return null;
                      const current = activePr.number === num;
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
                            onClick={() => selectPr(num)}
                            className="flex items-center gap-1.5 text-meta font-medium tabular-nums"
                          >
                            <PrStateIcon state={tabPr.state} isDraft={tabPr.isDraft} />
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

                  <div className="flex shrink-0 items-center gap-1">
                    <Button
                      variant={detailTab === "overview" ? "secondary" : "quiet"}
                      onClick={() => setDetailTab("overview")}
                    >
                      Overview
                    </Button>
                    <Button
                      variant={detailTab === "files" ? "secondary" : "quiet"}
                      icon={FileDiff}
                      onClick={() => setDetailTab("files")}
                    >
                      {activePr.changedFiles ? `Files (${activePr.changedFiles})` : "Files"}
                    </Button>
                  </div>
                </div>
              ) : null}

              {detailTab === "files" ? (
                <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
                  <FramedBar
                    size="tools"
                    start={
                      <div className="flex items-center gap-2">
                        <Text size="meta" tone="muted">
                          {prDiff
                            ? prDiff.files.length === 1
                              ? "1 file changed"
                              : `${prDiff.files.length} files changed`
                            : `${activePr.headRef} → ${activePr.baseRef}`}
                        </Text>
                        {activePr.additions ? (
                          <Text size="meta" className="font-mono text-tone-green tabular-nums">
                            +{activePr.additions}
                          </Text>
                        ) : null}
                        {activePr.deletions ? (
                          <Text size="meta" className="font-mono text-tone-red tabular-nums">
                            -{activePr.deletions}
                          </Text>
                        ) : null}
                      </div>
                    }
                  >
                    <div role="group" aria-label="Diff layout" className="flex items-center gap-0.5">
                      <IconButton
                        label="Unified diff"
                        variant={diffLayout === "unified" ? "secondary" : "quiet"}
                        aria-pressed={diffLayout === "unified"}
                        onClick={() => setDiffLayout("unified")}
                      >
                        <AlignJustify />
                      </IconButton>
                      <IconButton
                        label="Split diff"
                        variant={diffLayout === "split" || diffLayout === "auto" ? "secondary" : "quiet"}
                        aria-pressed={diffLayout === "split" || diffLayout === "auto"}
                        onClick={() => setDiffLayout("split")}
                      >
                        <Columns2 />
                      </IconButton>
                    </div>
                  </FramedBar>

                  <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto">
                    {prDiffLoading ? (
                      <PaneLoading label="Loading pull request diff" />
                    ) : prDiffError ? (
                      <ErrorState title="Couldn't load pull request diff" line={prDiffError} />
                    ) : !prDiff || prDiff.files.length === 0 ? (
                      <EmptyState title="No changed files in this pull request" />
                    ) : (
                      prDiff.files.map((file) => {
                        const open = !foldedFiles[file.path];
                        return (
                          <div
                            key={file.path}
                            className="border-b border-charcoal-border last:border-b-0"
                          >
                            <DiffFileHeader
                              path={file.path}
                              previousPath={file.previousPath ?? undefined}
                              leading={
                                <FileNameIcon
                                  name={fileNameFromPath(file.path)}
                                  className="size-4"
                                />
                              }
                              added={file.added}
                              removed={file.removed}
                              open={open}
                              onToggle={() =>
                                setFoldedFiles((prev) => ({
                                  ...prev,
                                  [file.path]: !prev[file.path],
                                }))
                              }
                            />
                            {open ? (
                              <DiffView
                                header={false}
                                layout={diffLayout}
                                input={{ patch: file.patch, path: file.path }}
                              />
                            ) : null}
                          </div>
                        );
                      })
                    )}
                  </div>
                </div>
              ) : (
                <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
                  <div className="misty-scrollbar-stable flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto px-6 py-4">
                    <div className="flex items-center justify-between gap-3">
                      <button
                        type="button"
                        onClick={() => activePr.url && void openExternalLink(activePr.url)}
                        className="inline-flex min-w-0 items-center gap-1.5 text-meta hover:underline"
                      >
                        {repoLabel ? (
                          <OverflowFadeText className="text-cream-muted">{repoLabel}</OverflowFadeText>
                        ) : null}
                        <span
                          className={`inline-flex shrink-0 items-center gap-1 font-medium tabular-nums ${prAccentTextClass(activePr)}`}
                        >
                          <span>{`#${activePr.number}`}</span>
                          {activePr.url ? <ExternalLink className="size-3.5 shrink-0" /> : null}
                        </span>
                      </button>

                      <div className="flex shrink-0 items-center gap-1">
                        <IconButton
                          label={`Checkout ${activePr.headRef}`}
                          disabled={actionBusy}
                          onClick={() => void checkoutBranch()}
                        >
                          <GitBranch />
                        </IconButton>

                        {activePr.state.toLowerCase() === "open" ? (
                          <>
                            <DropdownMenu>
                              <DropdownMenuTrigger asChild>
                                <Button
                                  variant="secondary"
                                  disabled={actionBusy}
                                  iconEnd={ChevronDown}
                                >
                                  Review
                                </Button>
                              </DropdownMenuTrigger>
                              <DropdownMenuContent align="end">
                                <MenuItem
                                  icon={CheckCircle2}
                                  label="Approve"
                                  onSelect={() => setReviewDialog("approve")}
                                />
                                <MenuItem
                                  icon={XCircle}
                                  label="Request changes"
                                  onSelect={() => setReviewDialog("request-changes")}
                                />
                              </DropdownMenuContent>
                            </DropdownMenu>

                            <IconButton
                              label={`Merge #${activePr.number}`}
                              variant="primary"
                              disabled={actionBusy || activePr.isDraft}
                              onClick={() => void mergePr()}
                            >
                              <GitMerge />
                            </IconButton>
                          </>
                        ) : null}

                        {activePr.url ? (
                          <IconButton
                            label="Copy pull request link"
                            onClick={() => {
                              void navigator.clipboard?.writeText(activePr.url);
                              notify({ message: "Copied pull request link." });
                            }}
                          >
                            <Link2 />
                          </IconButton>
                        ) : null}

                        <IconButton label="Refresh pull request" onClick={() => void load()}>
                          <RefreshCw />
                        </IconButton>
                      </div>
                    </div>

                    <div className="flex flex-col gap-2">
                      <Text size="title" weight="semibold" tone="bright" wrap>
                        {activePr.title}
                      </Text>
                      <div className="flex flex-wrap items-center gap-2 text-meta text-cream-muted">
                        <ForgeUserAvatar login={activePr.author} forge={forge} size="xs" />
                        <Text size="meta" weight="medium" tone="bright">
                          {activePr.author || "unknown"}
                        </Text>
                        {activePr.createdAt ? (
                          <Text size="meta" tone="muted">
                            {`opened ${relativeTime(activePr.createdAt)}`}
                          </Text>
                        ) : null}
                        <Badge tone="blue" className="font-mono">
                          {`${activePr.headRef} → ${activePr.baseRef}`}
                        </Badge>
                        {activePr.additions || activePr.deletions ? (
                          <span className="inline-flex items-center gap-1.5 font-mono tabular-nums">
                            <span className="text-tone-green">+{activePr.additions ?? 0}</span>
                            <span className="text-tone-red">-{activePr.deletions ?? 0}</span>
                          </span>
                        ) : null}
                      </div>
                    </div>

                    <div className="grid grid-cols-[110px_minmax(0,1fr)] items-center gap-y-2.5 text-meta">
                      <div className="flex items-center gap-1.5 text-cream-muted">
                        <GitPullRequest className="size-3.5 shrink-0" aria-hidden="true" />
                        <span>Status</span>
                      </div>
                      <div className="flex flex-wrap items-center gap-1.5">
                        <Badge
                          tone={prStateTone(activePr)}
                          variant={activePr.isDraft ? "secondary" : "default"}
                        >
                          {activePr.isDraft
                            ? "Draft"
                            : activePr.state.charAt(0).toUpperCase() +
                              activePr.state.slice(1).toLowerCase()}
                        </Badge>
                        {review ? <Badge tone={review.tone}>{review.label}</Badge> : null}
                      </div>

                      {(activePr.labels?.length ?? 0) > 0 ? (
                        <>
                          <div className="flex items-center gap-1.5 text-cream-muted">
                            <Tag className="size-3.5 shrink-0" aria-hidden="true" />
                            <span>Labels</span>
                          </div>
                          <div className="flex flex-wrap items-center gap-1.5">
                            {activePr.labels!.map((label) => (
                              <ForgeLabelBadge
                                key={label}
                                name={label}
                                color={activePr.labelColors?.[label]}
                              />
                            ))}
                          </div>
                        </>
                      ) : null}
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
                        activePr.body?.trim() ? (
                          <ForgeMarkdown text={activePr.body} />
                        ) : (
                          <Text size="meta" tone="muted">
                            No description provided.
                          </Text>
                        )
                      ) : null}
                    </div>

                    {(activePr.checks?.length ?? 0) > 0 ? (
                      <div className="flex flex-col gap-2">
                        <button
                          type="button"
                          onClick={() => setChecksOpen((v) => !v)}
                          className="inline-flex w-fit items-center gap-1 text-meta font-medium text-cream-muted hover:text-cream"
                        >
                          <span>{`Checks (${activePr.checks!.length})`}</span>
                          {checksOpen ? (
                            <ChevronDown className="size-3.5" />
                          ) : (
                            <ChevronRight className="size-3.5" />
                          )}
                        </button>
                        {checksOpen ? (
                          <RowGroup>
                            {activePr.checks!.map((check) => (
                              <div
                                key={check.name}
                                className="flex items-center justify-between gap-2 px-3 py-2"
                              >
                                <div className="flex min-w-0 items-center gap-2">
                                  {check.status === "pass" ? (
                                    <CheckCircle2
                                      className="size-4 shrink-0 text-tone-green"
                                      aria-hidden="true"
                                    />
                                  ) : check.status === "fail" ? (
                                    <XCircle
                                      className="size-4 shrink-0 text-tone-red"
                                      aria-hidden="true"
                                    />
                                  ) : (
                                    <Clock
                                      className="size-4 shrink-0 text-tone-amber"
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
                        ) : null}
                      </div>
                    ) : null}

                    <div className="flex flex-col gap-3">
                      <button
                        type="button"
                        onClick={() => setActivityOpen((v) => !v)}
                        className="inline-flex w-fit items-center gap-1 text-meta font-medium text-cream-muted hover:text-cream"
                      >
                        <span>
                          {activePr.reviewComments?.length
                            ? `Activity (${activePr.reviewComments.length})`
                            : "Activity"}
                        </span>
                        {activityOpen ? (
                          <ChevronDown className="size-3.5" />
                        ) : (
                          <ChevronRight className="size-3.5" />
                        )}
                      </button>
                      {activityOpen ? (
                        (activePr.reviewComments?.length ?? 0) > 0 ? (
                          <div className="flex flex-col gap-3">
                            {activePr.reviewComments!.map((comment) => (
                              <div
                                key={comment.id}
                                className="flex flex-col gap-2 rounded-xl border border-charcoal-border bg-row-hover p-3"
                              >
                                <div className="flex items-center justify-between gap-2 text-meta">
                                  <div className="flex items-center gap-2">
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
                                  {comment.path ? (
                                    <Badge variant="secondary" className="font-mono">
                                      {comment.line
                                        ? `${comment.path}:${comment.line}`
                                        : comment.path}
                                    </Badge>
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
                            No comments or reviews yet.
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
              )}
            </div>
          ) : (
            <EmptyState
              title="No pull request selected"
              line={
                webUrl
                  ? `Open pull requests for ${repoLabel || "this repository"} appear here with checks, reviews, and full diffs.`
                  : "Choose a pull request from the list or create a new one."
              }
              action={
                webUrl
                  ? { label: "Open on GitHub", onClick: () => void openExternalLink(`${webUrl}/pulls`) }
                  : undefined
              }
            />
          )}
        </SplitPane>
      </SplitPanes>

      <Dialog open={reviewDialog !== null} onOpenChange={(open) => !actionBusy && !open && setReviewDialog(null)}>
        <DialogContent size="md">
          <DialogHeader>
            <DialogTitle>
              {reviewDialog === "approve"
                ? `Approve #${activePr?.number ?? ""}`
                : `Request changes on #${activePr?.number ?? ""}`}
            </DialogTitle>
          </DialogHeader>
          <DialogBody className="grid gap-3">
            <Field label={reviewDialog === "approve" ? "Comment (optional)" : "Comment"}>
              <Textarea
                rows={4}
                autoFocus
                placeholder={
                  reviewDialog === "approve"
                    ? "Looks good to merge…"
                    : "Explain the requested changes…"
                }
                value={reviewBody}
                disabled={actionBusy}
                onChange={(event) => setReviewBody(event.target.value)}
              />
            </Field>
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" disabled={actionBusy} onClick={() => setReviewDialog(null)}>
              Cancel
            </Button>
            <Button
              variant={reviewDialog === "approve" ? "primary" : "danger"}
              disabled={actionBusy || (reviewDialog === "request-changes" && !reviewBody.trim())}
              onClick={() => void submitReview()}
            >
              {reviewDialog === "approve" ? "Approve" : "Request changes"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={creatingPr} onOpenChange={(open) => !submittingPr && setCreatingPr(open)}>
        <DialogContent size="md">
          <DialogHeader>
            <DialogTitle>{repoLabel ? `New pull request in ${repoLabel}` : "New pull request"}</DialogTitle>
          </DialogHeader>
          <DialogBody className="grid gap-3">
            <Field label="Title">
              <Input
                autoFocus
                placeholder="Pull request title"
                value={newTitle}
                disabled={submittingPr}
                onChange={(event) => setNewTitle(event.target.value)}
              />
            </Field>
            <Field label="Base branch">
              <Input
                placeholder={defaultBranch || "main"}
                value={newBase}
                disabled={submittingPr}
                onChange={(event) => setNewBase(event.target.value)}
              />
            </Field>
            <Field label="Description">
              <Textarea
                rows={4}
                placeholder="Describe your changes…"
                value={newBody}
                disabled={submittingPr}
                onChange={(event) => setNewBody(event.target.value)}
              />
            </Field>
            <label className="flex items-center gap-2 pt-1">
              <Switch checked={newDraft} onCheckedChange={setNewDraft} aria-label="Create as draft" />
              <Text size="meta" tone="muted">
                Create as draft
              </Text>
            </label>
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" disabled={submittingPr} onClick={() => setCreatingPr(false)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              disabled={submittingPr || !newTitle.trim()}
              onClick={() => void submitNewPr()}
            >
              Create pull request
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </section>
  );
}
