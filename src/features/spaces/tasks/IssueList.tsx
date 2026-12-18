// Adapted from Orca's task-page/github/listing/use-task-page-github-list-projection.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { ArrowUpDown, Filter, Plus, RefreshCw, Tag, Users, type LucideIcon } from "lucide-react";
import { useMemo, useState } from "react";
import {
  ActionBar,
  Button,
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
  SearchField,
  Separator,
  Text,
  type ForgeKind,
  type ActionBarItem,
} from "@misty/ui";
import type { ForgeIssue } from "@/features/agents/project_repository";
import {
  ForgeLabelBadge,
  ForgeUserAvatar,
  IssueStateIcon,
  forgeLabelName,
  relativeTime,
} from "./ForgeVisuals";

export type IssueStateFilter = "open" | "closed" | "all";
type IssueSort = "newest" | "updated" | "oldest";
const statuses: Record<IssueStateFilter, string> = { open: "Open", closed: "Closed", all: "All" };
const sorts: Record<IssueSort, string> = {
  newest: "Newest",
  updated: "Recently updated",
  oldest: "Oldest",
};

function menuAction<T extends string>(
  id: string,
  label: string,
  icon: LucideIcon,
  priority: number,
  options: [T, string][],
  value: T,
  onChange: (next: T) => void,
  selected = false,
): ActionBarItem {
  const menu = (
    <MenuRadioGroup value={value} onValueChange={(item) => onChange(item as T)}>
      {options.map(([id, label]) => (
        <MenuRadioItem key={id} value={id} label={label} />
      ))}
    </MenuRadioGroup>
  );
  return {
    id,
    label,
    icon,
    priority,
    menu,
    render: (mode) => (
      <DropdownMenu>
        <MenuTrigger
          variant={selected ? "primary" : "secondary"}
          label={label}
          icon={icon}
          iconOnly={mode === "icon" || id === "labels" || id === "authors"}
          chevron={id === "state"}
        />
        <DropdownMenuContent align="start">{menu}</DropdownMenuContent>
      </DropdownMenu>
    ),
  };
}

export function IssueList({
  issues,
  forge,
  repoLabel,
  loading,
  error,
  stateFilter,
  setStateFilter,
  activeNumber,
  selectIssue,
  load,
  onCreate,
}: {
  issues: ForgeIssue[];
  forge: ForgeKind;
  repoLabel: string;
  loading: boolean;
  error: string | null;
  stateFilter: IssueStateFilter;
  setStateFilter(next: IssueStateFilter): void;
  activeNumber?: number;
  selectIssue(number: number): void;
  load(): void;
  onCreate(): void;
}) {
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<IssueSort>("newest");
  const [labelFilter, setLabel] = useState("");
  const [authorFilter, setAuthor] = useState("");
  const labels = useMemo(
    () =>
      Array.from(new Set(issues.flatMap((issue) => issue.labels)))
        .filter(Boolean)
        .sort((a, b) => a.localeCompare(b)),
    [issues],
  );
  const authors = useMemo(() => {
    const seen = new Set<string>();
    const logins: string[] = [];
    for (const item of issues) {
      if (!item.author) continue;
      const key = item.author.toLowerCase();
      if (seen.has(key)) continue;
      seen.add(key);
      logins.push(item.author);
    }
    return logins.sort((a, b) => a.localeCompare(b));
  }, [issues]);
  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = issues.filter((item) => {
      if (labelFilter && !item.labels.includes(labelFilter)) return false;
      if (authorFilter && item.author.toLowerCase() !== authorFilter.toLowerCase()) return false;
      if (!q) return true;
      if (/^#\d+$/.test(q)) return String(item.number) === q.slice(1);
      return (
        item.title.toLowerCase().includes(q) ||
        String(item.number).includes(q) ||
        item.author.toLowerCase().includes(q) ||
        item.labels.some((label) => label.toLowerCase().includes(q)) ||
        item.assignees?.some((login) => login.toLowerCase().includes(q)) ||
        (item.body ?? "").toLowerCase().includes(q)
      );
    });
    return list.sort((a, b) => {
      if (sort === "oldest") return a.number - b.number;
      if (sort === "updated") {
        const ta = Date.parse(a.updatedAt || a.createdAt || "") || 0;
        const tb = Date.parse(b.updatedAt || b.createdAt || "") || 0;
        return tb - ta || b.number - a.number;
      }
      return b.number - a.number;
    });
  }, [issues, labelFilter, authorFilter, query, sort]);
  const filtering = Boolean(query || labelFilter || authorFilter);
  const reset = () => {
    setLabel("");
    setAuthor("");
    setQuery("");
  };
  const choices = (all: string, items: string[]): [string, string][] => [
    ["", all],
    ...items.map((item): [string, string] => [item, item]),
  ];
  const controls: ActionBarItem[] = [
    menuAction(
      "sort",
      "Sort",
      ArrowUpDown,
      1,
      Object.entries(sorts) as [IssueSort, string][],
      sort,
      setSort,
    ),
    menuAction(
      "state",
      statuses[stateFilter],
      Filter,
      4,
      Object.entries(statuses) as [IssueStateFilter, string][],
      stateFilter,
      setStateFilter,
    ),
  ];
  if (labels.length || labelFilter)
    controls.push(
      menuAction(
        "labels",
        labelFilter ? "Label: " + labelFilter : "Filter by label",
        Tag,
        labelFilter ? 3 : 2,
        choices("All labels", labels),
        labelFilter,
        setLabel,
        Boolean(labelFilter),
      ),
    );
  if (authors.length || authorFilter)
    controls.push(
      menuAction(
        "authors",
        authorFilter ? "Author: " + authorFilter : "Filter by author",
        Users,
        authorFilter ? 3 : 1,
        choices("All authors", authors),
        authorFilter,
        setAuthor,
        Boolean(authorFilter),
      ),
    );
  controls.push({
    id: "refresh",
    label: "Refresh issues",
    icon: RefreshCw,
    priority: 0,
    onSelect: load,
    render: () => (
      <IconButton variant="secondary" label="Refresh issues" onClick={load}>
        <RefreshCw />
      </IconButton>
    ),
  });
  return (
    <div className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden">
      <div className="flex shrink-0 flex-col gap-2 p-3">
        <SearchField
          framed
          containerClassName="w-full"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onClear={() => setQuery("")}
          placeholder="Search issues"
          aria-label="Search issues"
        />
        <ActionBar
          label="Issue controls"
          items={controls}
          end={
            <IconButton variant="secondary" label="New issue" onClick={onCreate}>
              <Plus />
            </IconButton>
          }
        />
      </div>
      <Separator />
      <div className="flex shrink-0 items-center gap-2 px-3.5 py-2">
        <ForgeMark kind={forge} />
        <Text full size="meta" tone="muted" className="min-w-0 flex-1">
          {[forgeLabelName(forge), repoLabel].filter(Boolean).join(" ")}
        </Text>
        <Text size="caption" tone="muted" className="shrink-0">
          {filtered.length === 1 ? "1 issue" : filtered.length + " issues"}
        </Text>
      </div>
      {filtering && filtered.length > 0 && (
        <Button variant="quiet" className="mx-2" onClick={reset}>
          Clear filters
        </Button>
      )}
      <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto px-2 pb-2">
        {loading ? (
          <PaneLoading inline label="Loading issues" />
        ) : error ? (
          <ErrorState
            title="Couldn't load issues"
            line={error}
            action={{ label: "Try again", onClick: load }}
          />
        ) : filtered.length === 0 ? (
          <EmptyState
            title={filtering ? "No matching issues" : "No issues"}
            line={
              filtering
                ? "Try clearing your search or filters."
                : "Create a new issue or switch the filter to All."
            }
            action={filtering ? { label: "Clear filters", onClick: reset } : undefined}
          />
        ) : (
          <div className="flex flex-col gap-0.5">
            {filtered.map((issue) => {
              const stamp = relativeTime(issue.updatedAt || issue.createdAt);
              return (
                <Pressable
                  key={issue.number}
                  aria-label={"Issue #" + issue.number + " " + issue.title}
                  wash="row"
                  selected={activeNumber === issue.number}
                  aria-current={activeNumber === issue.number || undefined}
                  onClick={() => selectIssue(issue.number)}
                  className="flex min-w-0 flex-col gap-1.5 rounded-lg px-2.5 py-2 text-left"
                >
                  <span className="flex w-full min-w-0 items-center gap-2">
                    <IssueStateIcon state={issue.state} />
                    <Text size="meta" tone="muted" className="shrink-0 tabular-nums">
                      #{issue.number}
                    </Text>
                    <Text
                      full
                      size="control"
                      weight="medium"
                      tone="bright"
                      className="min-w-0 flex-1"
                    >
                      {issue.title}
                    </Text>
                  </span>
                  <span className="flex w-full min-w-0 items-center justify-between gap-2 pl-6">
                    <span className="flex min-w-0 flex-1 items-center gap-1.5 overflow-hidden">
                      <ForgeUserAvatar login={issue.author} forge={forge} size="glyph" />
                      <Text full size="meta" tone="muted" className="min-w-0 shrink">
                        {issue.author || "unknown"}
                      </Text>
                      {issue.labels.slice(0, 2).map((label) => (
                        <ForgeLabelBadge
                          key={label}
                          name={label}
                          color={issue.labelColors?.[label]}
                        />
                      ))}
                      {issue.labels.length > 2 && (
                        <Text size="caption" tone="muted">
                          +{issue.labels.length - 2}
                        </Text>
                      )}
                    </span>
                    {stamp && (
                      <Text size="caption" tone="muted" className="shrink-0 tabular-nums">
                        {stamp}
                      </Text>
                    )}
                  </span>
                </Pressable>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
