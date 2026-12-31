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
} from "@misty-ui/desktop";
import {
  everyIssue,
  issueAuthors,
  issueLabels,
  issueSorts,
  issueStates,
  narrowsIssues,
  shownIssues,
  type IssueSearch,
  type IssueSort,
  type IssueStateFilter,
} from "@misty/work/git/issueList";
import { forgeLabelName, relativeTime } from "@misty/work/git/forgeWords";
import type { ForgeIssue } from "@/features/agents/projectRepository";
import { ForgeLabelBadge, ForgeUserAvatar, IssueStateIcon } from "./ForgeVisuals";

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
  const [search, setSearch] = useState(everyIssue);
  const { query, sort, label: labelFilter, author: authorFilter } = search;
  const change = (next: Partial<IssueSearch>) => setSearch((now) => ({ ...now, ...next }));
  const setQuery = (next: string) => change({ query: next });
  const labels = useMemo(() => issueLabels(issues), [issues]);
  const authors = useMemo(() => issueAuthors(issues), [issues]);
  const filtered = useMemo(() => shownIssues(issues, search), [issues, search]);
  const filtering = narrowsIssues(search);
  const reset = () => change({ query: "", label: "", author: "" });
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
      Object.entries(issueSorts) as [IssueSort, string][],
      sort,
      (next) => change({ sort: next }),
    ),
    menuAction(
      "state",
      issueStates[stateFilter],
      Filter,
      4,
      Object.entries(issueStates) as [IssueStateFilter, string][],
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
        (next) => change({ label: next }),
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
        (next) => change({ author: next }),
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
          wide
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
            <IconButton variant="primary" label="New issue" onClick={onCreate}>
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
        <Button variant="quiet" className="self-center" onClick={reset}>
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
