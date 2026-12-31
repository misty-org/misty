import { useCallback, useEffect, useMemo, useState } from "react";
import {
  ExternalLink,
  GitMerge,
  GitPullRequest,
  GitPullRequestClosed,
  RefreshCw,
} from "lucide-react";
import {
  Badge,
  ChoiceGroup,
  EmptyState,
  ErrorState,
  FramedBar,
  IconButton,
  ListRow,
  PaneLoading,
  SearchField,
  Text,
} from "@misty-ui/desktop";
import {
  repositoryForgeAPI,
  type ForgePullRequest,
} from "@/features/agents/context-panel/repositoryForgeApi";
import { useChatFolder } from "@/features/agents/shared-folders/chatFolder";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import { threadFoldersPort } from "@/shared/lib/threadFoldersPort";

type PrStateFilter = "open" | "merged" | "closed" | "all";

interface RepoPrGroup {
  repoPath: string;
  repoName: string;
  prs: ForgePullRequest[];
  error?: string;
}

export default function BuildPullRequestsPane({ conversationId }: { conversationId: string }) {
  const { folder: chatFolder } = useChatFolder(conversationId);
  const [stateFilter, setStateFilter] = useState<PrStateFilter>("open");
  const [query, setQuery] = useState("");
  const [groups, setGroups] = useState<RepoPrGroup[]>([]);
  const [loading, setLoading] = useState(false);

  const repoPaths = useMemo(() => {
    const port = threadFoldersPort.maybe();
    const primary = port?.getPrimaryFolder?.(conversationId) || chatFolder || "";
    const extras = port?.getExtraFolders(conversationId).map((f) => f.checkoutPath) ?? [];
    return [...new Set([primary, ...extras].filter(Boolean))];
  }, [chatFolder, conversationId]);

  const load = useCallback(async () => {
    if (repoPaths.length === 0) {
      setGroups([]);
      return;
    }
    setLoading(true);
    try {
      const results = await Promise.all(
        repoPaths.map(async (repoPath): Promise<RepoPrGroup> => {
          const repoName = repoPath.split(/[\\/]/).filter(Boolean).pop() ?? repoPath;
          try {
            const prs = await repositoryForgeAPI.pullRequests(repoPath, stateFilter);
            return { repoPath, repoName, prs };
          } catch (cause) {
            return {
              repoPath,
              repoName,
              prs: [],
              error: cause instanceof Error ? cause.message : String(cause),
            };
          }
        }),
      );
      setGroups(results);
    } finally {
      setLoading(false);
    }
  }, [repoPaths, stateFilter]);

  useEffect(() => {
    void load();
  }, [load]);

  const normalizedQuery = query.trim().toLowerCase();
  const filteredGroups = useMemo(
    () =>
      groups.map((group) => ({
        ...group,
        prs: group.prs.filter((pr) => {
          if (!normalizedQuery) return true;
          const haystack =
            `${pr.number} ${pr.title} ${pr.headRef} ${pr.baseRef} ${pr.author}`.toLowerCase();
          return haystack.includes(normalizedQuery);
        }),
      })),
    [groups, normalizedQuery],
  );

  const totalCount = filteredGroups.reduce((sum, g) => sum + g.prs.length, 0);
  const port = threadFoldersPort.maybe();

  return (
    <div className="flex h-full min-h-0 flex-1 flex-col">
      <FramedBar
        start={
          <SearchField
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onClear={() => setQuery("")}
            placeholder="Filter pull requests…"
            aria-label="Filter pull requests"
          />
        }
      >
        <IconButton label="Refresh pull requests" disabled={loading} onClick={() => void load()}>
          <RefreshCw className={loading ? "animate-spin" : undefined} />
        </IconButton>
      </FramedBar>
      <div className="flex items-center justify-between gap-2 border-b border-[var(--workbench-divider)] px-3 py-1.5">
        <ChoiceGroup<PrStateFilter>
          label="Pull request state"
          size="sm"
          value={stateFilter}
          onChange={(next) => setStateFilter(next)}
          options={[
            { value: "open", label: "Open" },
            { value: "merged", label: "Merged" },
            { value: "closed", label: "Closed" },
            { value: "all", label: "All" },
          ]}
        />
        <Text size="caption" tone="muted">
          {totalCount} {totalCount === 1 ? "PR" : "PRs"}
        </Text>
      </div>
      <div className="misty-scrollbar-stable flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-2">
        {loading && groups.length === 0 ? (
          <PaneLoading label="Loading pull requests" />
        ) : repoPaths.length === 0 ? (
          <EmptyState
            icon={GitPullRequest}
            title="No repository attached"
            line="Open a Git folder to view its pull requests beside this chat."
          />
        ) : (
          filteredGroups.map((group) => (
            <div key={group.repoPath} className="flex flex-col gap-1">
              <div className="flex items-center justify-between px-1.5 py-0.5">
                <Text size="caption" weight="medium" tone="muted">
                  {group.repoName}
                </Text>
                <Text size="caption" tone="muted">
                  {group.prs.length}
                </Text>
              </div>
              {group.error ? (
                <ErrorState
                  title={`Couldn't load PRs for ${group.repoName}`}
                  line={group.error}
                  action={{ label: "Try again", onClick: () => void load() }}
                />
              ) : group.prs.length === 0 ? (
                <Text size="meta" tone="muted" className="px-2 py-2">
                  No {stateFilter === "all" ? "" : `${stateFilter} `}pull requests match.
                </Text>
              ) : (
                group.prs.map((pr) => {
                  const owner = port?.findOwnerForBranch?.(group.repoPath, pr.headRef);
                  const stateLower = pr.state.toLowerCase();
                  const Icon =
                    stateLower === "merged"
                      ? GitMerge
                      : stateLower === "closed"
                        ? GitPullRequestClosed
                        : GitPullRequest;
                  const tone =
                    stateLower === "merged" ? "violet" : stateLower === "closed" ? "red" : "green";
                  return (
                    <ListRow
                      key={`${group.repoPath}#${pr.number}`}
                      leading={Icon}
                      label={`#${pr.number} ${pr.title}`}
                      description={`${pr.headRef} → ${pr.baseRef}, by ${pr.author}`}
                      onOpen={() => {
                        if (pr.url) void openExternalLink(pr.url);
                      }}
                      trailing={
                        <div className="flex items-center gap-1.5">
                          {owner ? <Badge tone="blue">{owner.title}</Badge> : null}
                          <Badge tone={tone}>{pr.isDraft ? "Draft" : pr.state}</Badge>
                          {pr.url ? (
                            <IconButton
                              label="Open pull request in browser"
                              onClick={(event) => {
                                event.stopPropagation();
                                void openExternalLink(pr.url);
                              }}
                            >
                              <ExternalLink />
                            </IconButton>
                          ) : null}
                        </div>
                      }
                    />
                  );
                })
              )}
            </div>
          ))
        )}
      </div>
    </div>
  );
}
