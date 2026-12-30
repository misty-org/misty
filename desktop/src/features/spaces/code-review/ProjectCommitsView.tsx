import { ArrowLeft, ExternalLink, GitBranch, GitGraph, List, RefreshCw } from "lucide-react";
import { useMemo, useState } from "react";
import {
  Badge,
  CommitHistoryMore,
  GitCommitGraph,
  GitCommitMenu,
  type GitCommitActions,
  GitCommitDetails,
  EmptyState,
  ErrorState,
  FramedBar,
  IconButton,
  PaneLoading,
  Pressable,
  SearchField,
  Separator,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Text,
  notify,
} from "@misty/ui";
import { forgeKindFromUrl, relativeTime } from "@misty/work/git/forge_words";
import { useUserStore } from "@/features/account/core";
import { useCommitActions } from "./CommitActionsReview";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { useCheckoutHistory } from "@/shared/lib/use_checkout_history";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import { ForgeUserAvatar } from "./ForgeVisuals";
import { WorkDraftDialog } from "@/features/spaces/tasks/WorkDraftDialog";
import { explainCommitPrompt, openRemoteCommit } from "./commit_actions";
import { commitCompareKey, createCommitCompareReads } from "./git_history_commit_compare";
import { useDiffDisplay } from "@/features/settings/diff_display";
import { RepositoryDiffFiles } from "./RepositoryDiffFiles";

export function ProjectCommitsView(props: Omit<Parameters<typeof CheckoutCommits>[0], "account">) {
  const account = useUserStore((state) => state.me?.id || state.accountId);
  return (
    <CheckoutCommits
      key={JSON.stringify([account, props.spaceId, props.checkout])}
      {...props}
      account={account}
    />
  );
}

function CheckoutCommits({
  account,
  spaceId,
  checkout,
  repoLabel,
  webUrl,
  branchLabel,
  onBack,
}: {
  account: string;
  spaceId?: string;
  checkout: string;
  repoLabel: string;
  webUrl: string | null;
  branchLabel: string;
  onBack?(): void;
}) {
  const [readCompare, setReadCompare] = useState(createCommitCompareReads);
  const [explain, setExplain] = useState<string>();
  const local = useCommitActions(account, checkout);
  const actions: GitCommitActions = {
    ...local.actions,
    onOpenRemote: (commit) => void openRemoteCommit(checkout, commit.sha),
    onExplain: spaceId
      ? (commit) => {
          const prompt = explainCommitPrompt(commit.sha);
          if (!prompt) {
            notify({ message: "Refresh history to load the full commit hash.", tone: "error" });
            return;
          }
          setExplain(prompt);
        }
      : undefined,
  };
  const [comparison, setComparison] = useState<{ sha: string; parentNumber: number }>();
  const [graph, setGraph] = useState(true);
  const [query, setQuery] = useState("");
  const {
    commits,
    loading,
    error,
    more,
    appending,
    loadMore,
    reload: loadCommits,
  } = useCheckoutHistory(checkout, repositoryForgeAPI.commits);
  const display = useDiffDisplay();
  const [selectedSha, setSelectedSha] = useState<string | null>(null);
  const filteredCommits = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return commits;
    return commits.filter(
      (item) =>
        item.subject.toLowerCase().includes(q) ||
        item.sha.toLowerCase().includes(q) ||
        item.decorations?.toLowerCase().includes(q) ||
        item.body?.toLowerCase().includes(q) ||
        item.author.toLowerCase().includes(q),
    );
  }, [commits, query]);

  const supported = Array.isArray(commits[0]?.parentIds);
  const graphVisible = graph && supported && !query.trim();
  const ids = useMemo(() => new Set(commits.map((commit) => commit.sha)), [commits]);
  const selectedCommit =
    filteredCommits.find((commit) => commit.sha === selectedSha) ?? filteredCommits[0] ?? null;

  const merge = (selectedCommit?.parentIds?.length ?? 0) > 1;
  const parentNumber =
    merge && selectedCommit && comparison?.sha === selectedCommit.sha ? comparison.parentNumber : 1;
  const older = more && <CommitHistoryMore loading={appending} error={error} onLoad={loadMore} />;

  return (
    <section
      aria-label="Commits"
      className="@container flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
    >
      <FramedBar
        size="tools"
        start={
          <div className="flex min-w-0 flex-1 items-center gap-1">
            {onBack && (
              <IconButton label="Back to changes" onClick={onBack}>
                <ArrowLeft />
              </IconButton>
            )}
            <SearchField
              framed
              containerClassName="w-full max-w-sm"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onClear={() => setQuery("")}
              placeholder="Filter commits, branches or tags…"
              aria-label="Filter commits"
            />
          </div>
        }
      >
        {repoLabel ? (
          <div className="hidden max-w-48 items-center gap-1.5 @xl:flex">
            <GitBranch className="shrink-0 text-tone-violet" aria-hidden="true" />
            <Text as="span" full size="meta" tone="muted">
              {branchLabel ? `${repoLabel} (${branchLabel})` : repoLabel}
            </Text>
          </div>
        ) : null}
        {supported && !query.trim() && (
          <IconButton
            label={graphVisible ? "Show commit list" : "Show commit graph"}
            onClick={() => setGraph((value) => !value)}
          >
            {graphVisible ? <List /> : <GitGraph />}
          </IconButton>
        )}
        {webUrl ? (
          <IconButton
            label="Open repository in browser"
            onClick={() => void openExternalLink(webUrl)}
          >
            <ExternalLink />
          </IconButton>
        ) : null}
        <IconButton
          label="Refresh"
          onClick={() => {
            setReadCompare(createCommitCompareReads);
            local.refresh();
            loadCommits();
          }}
        >
          <RefreshCw />
        </IconButton>
      </FramedBar>
      {local.bar}
      {local.dialog}

      {loading ? (
        <PaneLoading label="Loading commits" />
      ) : error && !commits.length ? (
        <ErrorState
          title="Couldn't load commits"
          line={error}
          action={{ label: "Try again", onClick: () => void loadCommits() }}
        />
      ) : filteredCommits.length === 0 ? (
        <>
          <EmptyState title={query ? "No matching commits" : "No commits found"} />
          {older}
        </>
      ) : (
        <SplitPanes direction="horizontal" className="min-h-0 flex-1 overflow-hidden">
          <SplitPane
            defaultSize={34}
            minSize={20}
            maxSize={50}
            className="flex min-h-0 flex-col overflow-hidden"
          >
            <div className="misty-scrollbar-stable h-full min-h-0 flex-1 overflow-y-auto p-1.5">
              <div className="flex flex-col gap-0.5">
                {graphVisible ? (
                  <GitCommitGraph
                    actions={actions}
                    commits={commits}
                    selected={selectedCommit?.sha}
                    onSelect={setSelectedSha}
                    formatDate={relativeTime}
                  />
                ) : (
                  filteredCommits.map((commit) => (
                    <GitCommitMenu key={commit.sha} commit={commit} {...actions}>
                      <Pressable
                        wash="row"
                        selected={selectedCommit?.sha === commit.sha}
                        onClick={() => setSelectedSha(commit.sha)}
                        className="flex flex-col gap-1.5 rounded-lg px-2.5 py-2 text-left"
                      >
                        <div className="flex items-center justify-between gap-2">
                          <Text
                            full
                            size="control"
                            weight="medium"
                            tone="bright"
                            className="min-w-0 flex-1"
                          >
                            {commit.subject}
                          </Text>
                          <Badge tone="blue" className="shrink-0 text-micro">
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
                            <Text full size="meta" tone="muted" className="min-w-0">
                              {commit.author}
                            </Text>
                          </div>
                          <Text size="caption" tone="muted" className="shrink-0 tabular-nums">
                            {relativeTime(commit.dateIso)}
                          </Text>
                        </div>
                      </Pressable>
                    </GitCommitMenu>
                  ))
                )}
                {older}
              </div>
            </div>
          </SplitPane>
          <SplitHandle direction="horizontal" seam label="Resize panes" />
          <SplitPane className="flex min-h-0 flex-col overflow-hidden">
            <div className="flex h-full min-h-0 flex-col overflow-hidden">
              {selectedCommit ? (
                <div className="flex shrink-0 items-center justify-between gap-3 px-4 py-2.5">
                  <div className="flex min-w-0 flex-col gap-1">
                    <Text full size="control" weight="semibold" tone="bright">
                      {selectedCommit.subject}
                    </Text>
                    <div className="flex items-center gap-2">
                      <ForgeUserAvatar
                        login={selectedCommit.author}
                        forge={forgeKindFromUrl(webUrl)}
                        size="glyph"
                      />
                      <Text size="meta" tone="default">
                        {selectedCommit.author}
                      </Text>
                      {selectedCommit.dateIso ? (
                        <Text size="caption" tone="muted">
                          {relativeTime(selectedCommit.dateIso)}
                        </Text>
                      ) : null}
                    </div>
                  </div>
                </div>
              ) : null}

              {selectedCommit && (
                <GitCommitDetails
                  actions={actions}
                  commit={selectedCommit}
                  comparison={
                    merge
                      ? {
                          parentNumber,
                          onChange: (value) =>
                            setComparison({ sha: selectedCommit.sha, parentNumber: value }),
                        }
                      : undefined
                  }
                  parentLoaded={(sha) => ids.has(sha)}
                  onParent={(sha) => {
                    setQuery("");
                    setSelectedSha(sha);
                  }}
                />
              )}
              <Separator />
              {selectedCommit && (
                <RepositoryDiffFiles
                  spaceId={spaceId}
                  key={commitCompareKey(selectedCommit, parentNumber)}
                  compareKey={commitCompareKey(selectedCommit, parentNumber)}
                  readCompare={readCompare}
                  parentNumber={merge ? parentNumber : undefined}
                  sha={selectedCommit.sha}
                  checkout={checkout}
                  display={display}
                />
              )}
            </div>
          </SplitPane>
        </SplitPanes>
      )}
      {explain && spaceId && (
        <WorkDraftDialog
          title="Explain commit with agent"
          spaceId={spaceId}
          checkout={checkout}
          repoLabel={repoLabel}
          branch={branchLabel}
          prompt={explain}
          onClose={() => setExplain(undefined)}
        />
      )}
    </section>
  );
}
