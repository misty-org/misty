import { ArrowUpDown, Filter, Plus, RefreshCw } from "lucide-react";
import { useMemo, useState } from "react";
import {
  ActionBar,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  ErrorState,
  ForgeMark,
  IconButton,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  PaneLoading,
  Pressable,
  PullRequestChecks,
  SearchField,
  Separator,
  Text,
  type ForgeKind,
} from "@misty-ui/desktop";
import { forgeLabelName, relativeTime } from "@misty/work/git/forgeWords";
import type { ForgePullRequest } from "@/features/agents/projectRepository";
import { ForgeUserAvatar, PrStateIcon } from "./ForgeVisuals";

export type PrStateFilter = "open" | "merged" | "closed" | "all";
type PrSort = "newest" | "updated" | "oldest";
const statuses: Record<PrStateFilter, string> = {
  open: "Open",
  merged: "Merged",
  closed: "Closed",
  all: "All",
};

export function PullRequestList({
  initialSort = "newest",
  prs,
  forge,
  repoLabel,
  loading,
  error,
  stateFilter,
  setStateFilter,
  activeNumber,
  selectPr,
  load,
  onCreate,
}: {
  initialSort?: PrSort;
  prs: ForgePullRequest[];
  forge: ForgeKind;
  repoLabel: string;
  loading: boolean;
  error: string | null;
  stateFilter: PrStateFilter;
  setStateFilter(next: PrStateFilter): void;
  activeNumber?: number;
  selectPr(number: number): void;
  load(): void;
  onCreate(): void;
}) {
  const [sort, setSort] = useState<PrSort>(initialSort);
  const [query, setQuery] = useState("");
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

  const sortMenu = (
    <MenuRadioGroup value={sort} onValueChange={(value) => setSort(value as PrSort)}>
      <MenuRadioItem value="newest" label="Newest" />
      <MenuRadioItem value="updated" label="Recently updated" />
      <MenuRadioItem value="oldest" label="Oldest" />
    </MenuRadioGroup>
  );
  const filterMenu = (
    <MenuRadioGroup
      value={stateFilter}
      onValueChange={(value) => setStateFilter(value as PrStateFilter)}
    >
      {Object.entries(statuses).map(([value, label]) => (
        <MenuRadioItem key={value} value={value} label={label} />
      ))}
    </MenuRadioGroup>
  );
  return (
    <div className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden">
      <div className="flex shrink-0 flex-col gap-2 p-3">
        <SearchField
          framed
          wide
          containerClassName="w-full"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onClear={() => setQuery("")}
          placeholder="Search pull requests"
          aria-label="Search pull requests"
        />
        <ActionBar
          label="Pull request controls"
          items={[
            {
              id: "sort",
              label: "Sort",
              icon: ArrowUpDown,
              priority: 1,
              menu: sortMenu,
              render: (mode) => (
                <DropdownMenu>
                  <MenuTrigger
                    variant="secondary"
                    label="Sort"
                    icon={ArrowUpDown}
                    iconOnly={mode === "icon"}
                    chevron={false}
                  />
                  <DropdownMenuContent align="start">{sortMenu}</DropdownMenuContent>
                </DropdownMenu>
              ),
            },
            {
              id: "filter",
              label: statuses[stateFilter],
              icon: Filter,
              priority: 3,
              menu: filterMenu,
              render: (mode) => (
                <DropdownMenu>
                  <MenuTrigger
                    variant="secondary"
                    label={statuses[stateFilter]}
                    icon={Filter}
                    iconOnly={mode === "icon"}
                  />
                  <DropdownMenuContent align="start">{filterMenu}</DropdownMenuContent>
                </DropdownMenu>
              ),
            },
            {
              id: "refresh",
              label: "Refresh pull requests",
              icon: RefreshCw,
              priority: 0,
              onSelect: load,
              render: () => (
                <IconButton variant="secondary" label="Refresh pull requests" onClick={load}>
                  <RefreshCw />
                </IconButton>
              ),
            },
          ]}
          end={
            <IconButton variant="primary" label="New pull request" onClick={onCreate}>
              <Plus />
            </IconButton>
          }
        />
      </div>
      <Separator />
      <div className="flex shrink-0 items-center gap-2 px-3.5 py-2">
        <ForgeMark kind={forge} />
        <Text size="meta" tone="muted" full className="min-w-0 flex-1">
          {repoLabel ? `${forgeLabelName(forge)} ${repoLabel}` : forgeLabelName(forge)}
        </Text>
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
              const selected = activeNumber === pr.number;
              const stamp = relativeTime(pr.updatedAt || pr.createdAt);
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
                    <Text
                      full
                      size="control"
                      weight="medium"
                      tone="bright"
                      className="min-w-0 flex-1"
                    >
                      {pr.title}
                    </Text>
                  </div>
                  <div className="flex items-center justify-between gap-2 pl-6">
                    <div className="flex min-w-0 flex-1 items-center gap-1.5 overflow-hidden">
                      <ForgeUserAvatar login={pr.author} forge={forge} size="glyph" />
                      <Text full size="meta" tone="muted" className="min-w-0 shrink">
                        {`${pr.author || "unknown"} on ${pr.headRef}`}
                      </Text>
                    </div>
                    <div className="flex shrink-0 items-center gap-1.5">
                      <PullRequestChecks compact checks={pr.checks ?? []} />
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
  );
}
