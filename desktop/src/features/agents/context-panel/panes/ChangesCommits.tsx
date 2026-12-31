import {
  CommitHistoryMore,
  EmptyState,
  ErrorState,
  GitCommitDetails,
  GitCommitGraph,
  PaneLoading,
  RowItem,
  Surface,
  Text,
} from "@misty-ui/desktop";
import type { GitCommitItem } from "@/features/agents/context-panel/repositoryForgeApi";
import type { useCheckoutHistory } from "@/shared/lib/useCheckoutHistory";

/** The commits of the chat's folder, as a list or a graph with the picked commit's details. */
export function ChangesCommits({
  history,
  graph,
  selectedSha,
  onSelect,
  emptyTitle,
}: {
  history: ReturnType<typeof useCheckoutHistory<GitCommitItem>>;
  graph: boolean;
  selectedSha?: string;
  onSelect(sha: string): void;
  emptyTitle: string;
}) {
  const { loading, error, commits } = history;
  const picked = commits.find((commit) => commit.sha === selectedSha) ?? commits[0];
  if (loading) return <PaneLoading label="Loading commits" />;
  if (error && !commits.length)
    return (
      <ErrorState
        title="Could not load commits"
        line={error}
        action={{ label: "Try again", onClick: history.reload }}
      />
    );
  if (!picked) return <EmptyState title={emptyTitle} />;
  return (
    <div className="flex flex-col">
      {graph ? (
        <>
          <Surface tone="page" className="sticky top-0 z-(--stack-raised) border-b pt-2">
            <Text className="px-3" size="control" weight="medium" full>
              {picked.subject}
            </Text>
            <GitCommitDetails
              commit={picked}
              parentLoaded={(sha) => commits.some((item) => item.sha === sha)}
              onParent={onSelect}
            />
          </Surface>
          <GitCommitGraph commits={commits} selected={picked.sha} onSelect={onSelect} />
        </>
      ) : (
        commits.map((commit) => (
          <RowItem key={commit.sha} multiline group={false} className="justify-between">
            <div className="min-w-0">
              <Text as="p" full size="control">
                {commit.subject}
              </Text>
              <div className="flex min-w-0 items-center gap-(--ui-row-gap)">
                <Text size="meta" tone="muted" className="shrink-0">
                  {commit.shortSha}
                </Text>
                <Text size="meta" tone="muted">
                  {commit.author}
                </Text>
              </div>
            </div>
          </RowItem>
        ))
      )}
      {history.more && (
        <CommitHistoryMore loading={history.appending} error={error} onLoad={history.loadMore} />
      )}
    </div>
  );
}
