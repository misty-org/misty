import { useState } from "react";
import { ChoiceGroup, ListRow, Meter, Text } from "@misty-ui/desktop";
import { cycleDays, cycleName } from "@misty/work/tasks/cycles";
import { optionIcon } from "./TaskIcons";
import { CycleGlance } from "./places/CycleGlance";
import type { TasksPageState } from "./useTasksPageState";
import {
  choicePicked,
  filterOptionCount,
  filterOptions,
  setChoice,
  subjectFilter,
} from "@misty/work/tasks/taskFilters";
import { filterTasks, type BaseSubject } from "@misty/work/tasks/taskView";

type Part = Extract<BaseSubject, "assignee" | "labels" | "priority" | "team" | "project" | "cycle">;

const parts: { value: Part; label: string }[] = [
  { value: "assignee", label: "Assignees" },
  { value: "labels", label: "Labels" },
  { value: "priority", label: "Priority" },
  { value: "project", label: "Projects" },
  { value: "cycle", label: "Cycles" },
  { value: "team", label: "Teams" },
];

/** How the open view's tasks split up. Picking a part narrows the list to it. */
export function TaskBreakdown({ s }: { s: TasksPageState }) {
  const { team, viewTasks, filter, filterFrom } = s;
  const offered = parts.filter(
    ({ value }) => value === "assignee" || filterOptions(value, filterFrom).length,
  );
  const [chosen, setChosen] = useState<Part>("assignee");
  const part = offered.some(({ value }) => value === chosen) ? chosen : "assignee";
  const picked = subjectFilter(filter, part);
  // Counts what the list shows, and what it would show if another choice of this part were picked.
  const others = filter.subjects.filter(({ subject }) => subject !== part);
  const shown = filterTasks(viewTasks, { ...filter, subjects: others }, s.display.weekStart);
  const rows = filterOptions(part, filterFrom)
    .map((option) => ({ option, count: filterOptionCount(part, option.value, shown) ?? 0 }))
    .filter(({ option, count }) => count || choicePicked(picked, option.value))
    .sort((a, b) => b.count - a.count);
  const { project, cycle } = s.list;
  const counted = (project ?? cycle) ? [project ?? cycle!] : team ? [team] : s.teams;
  const total = counted.reduce((sum, item) => sum + item.task_count, 0);
  const done = counted.reduce((sum, item) => sum + item.done_count, 0);
  const about = project?.summary ?? (cycle ? cycleDays(cycle) : team?.description);
  return (
    <aside
      aria-label="Breakdown"
      className="misty-scrollbar-rounded min-h-0 flex-1 overflow-y-auto"
    >
      <div className="flex flex-col gap-2 px-4 pt-4 pb-3">
        <Text size="body" weight="semibold" tone="bright">
          {project?.name ?? (cycle ? cycleName(cycle) : (team?.name ?? s.view.name))}
        </Text>
        {about ? (
          <Text size="control" tone="muted" wrap>
            {about}
          </Text>
        ) : null}
        {total ? (
          <>
            <Meter label="Finished tasks" share={done / total} progress />
            <Text size="meta" tone="muted">{`${done} of ${total} tasks finished`}</Text>
          </>
        ) : null}
        {cycle ? <CycleGlance s={s} cycle={cycle} /> : null}
      </div>
      <div className="px-3">
        <ChoiceGroup
          label="Break down by"
          size="sm"
          value={part}
          onChange={setChosen}
          options={offered}
        />
      </div>
      <div className="flex flex-col gap-0.5 px-2 pt-1 pb-3">
        {rows.map(({ option, count }) => {
          const on = choicePicked(picked, option.value);
          return (
            <ListRow
              key={option.value}
              label={option.label}
              leading={optionIcon(option, s.people.everyone, s.data.setups, s.placeProjects)}
              selected={on}
              trailing={
                <Text size="control" tone="muted" className="pr-1 tabular-nums">
                  {count}
                </Text>
              }
              onOpen={() => s.setFilter(setChoice(filter, part, option.value, !on))}
            />
          );
        })}
        {rows.length ? null : (
          <Text size="control" tone="muted" className="px-2 py-1">
            Nothing to break down
          </Text>
        )}
      </div>
    </aside>
  );
}
