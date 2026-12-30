import { useMemo } from "react";
import { Activity, ArrowUpDown, Folder, Monitor, Tag } from "lucide-react";
import { ActionBar, SearchField } from "@misty/ui";
import { THREAD_LABEL_PRESETS, type BuildThread } from "./build_threads";
import {
  historySorts,
  historyStatuses,
  hostNameOf,
  repoNameOf,
  type HistoryFilter,
} from "./build_history_filter";
import { filterMenuItem } from "./FilterMenuItem";

const namesOf = (threads: readonly BuildThread[], nameOf: (thread: BuildThread) => string) =>
  [...new Set(threads.map(nameOf))]
    .sort((a, b) => a.localeCompare(b))
    .map((name) => ({ value: name, label: name }));

/** The search over every chat of Build, and what narrows and orders them. */
export function BuildHistoryFilterBar({
  threads,
  filter,
  onChange,
}: {
  threads: readonly BuildThread[];
  filter: HistoryFilter;
  onChange(change: Partial<HistoryFilter>): void;
}) {
  const repos = useMemo(() => namesOf(threads, repoNameOf), [threads]);
  const hosts = useMemo(() => namesOf(threads, hostNameOf), [threads]);
  const labels = useMemo(() => {
    const names = new Map<string, string>();
    for (const preset of THREAD_LABEL_PRESETS) names.set(preset.id, preset.name);
    for (const thread of threads) {
      for (const label of thread.labels ?? []) names.set(label.id, label.name);
    }
    return [...names].map(([value, label]) => ({ value, label }));
  }, [threads]);

  return (
    <div className="flex min-w-0 items-center gap-1.5">
      <SearchField
        aria-label="Filter Build history"
        placeholder="Filter by title, repo, branch, label…"
        value={filter.query}
        onChange={(event) => onChange({ query: event.target.value })}
        onClear={() => onChange({ query: "" })}
        containerClassName="min-w-48 flex-1"
      />
      <ActionBar
        label="Filters"
        width="content"
        items={[
          filterMenuItem({
            id: "status",
            icon: Activity,
            label: "Status filter",
            value: filter.status,
            options: historyStatuses,
            priority: 6,
            onChange: (status) => onChange({ status }),
          }),
          filterMenuItem({
            id: "label",
            icon: Tag,
            label: "Label filter",
            value: filter.label,
            options: [{ value: "all", label: "All labels" }, ...labels],
            priority: 3,
            onChange: (label) => onChange({ label }),
          }),
          filterMenuItem({
            id: "repo",
            icon: Folder,
            label: "Repository filter",
            value: filter.repo,
            options: [{ value: "all", label: "All repos" }, ...repos],
            priority: 5,
            onChange: (repo) => onChange({ repo }),
          }),
          ...(hosts.length > 1
            ? [
                filterMenuItem({
                  id: "host",
                  icon: Monitor,
                  label: "Host filter",
                  value: filter.host,
                  options: [{ value: "all", label: "All hosts" }, ...hosts],
                  priority: 2,
                  onChange: (host) => onChange({ host }),
                }),
              ]
            : []),
          filterMenuItem({
            id: "sort",
            icon: ArrowUpDown,
            label: "Sort history",
            value: filter.sortBy,
            options: historySorts,
            priority: 4,
            onChange: (sortBy) => onChange({ sortBy }),
          }),
        ]}
      />
    </div>
  );
}
