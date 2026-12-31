import { useEffect, useState } from "react";
import { CycleChart, Input, ListRow, RowGroup, TaskChip, Text } from "@misty-ui/desktop";
import { CalendarDays, Gauge } from "lucide-react";
import { cycleCapacity, cycleLength, cycleTime } from "@misty/work/tasks/cycles";
import type { TeamCycle, TeamCycleChange, TeamCycleDay } from "@misty/work/tasks/projectTypes";
import { plainDay } from "@misty/work/tasks/taskDates";
import { TaskDatePicker } from "@/features/spaces/tasks/TaskPickers";
import { failed } from "@/features/spaces/tasks/taskErrors";
import { tasksAPI } from "@/features/spaces/tasks/tasksApi";
import type { TasksPageState } from "@/features/spaces/tasks/useTasksPageState";

/** How a cycle goes day by day, what it is for, when it ends and how much fits in one. */
export function CycleGlance({ s, cycle }: { s: TasksPageState; cycle: TeamCycle }) {
  const { work, place } = s;
  const [read, setRead] = useState<{ id: string; days: TeamCycleDay[] }>();
  const { id, task_count, started_count, done_count } = cycle;
  const time = cycleTime(cycle);
  useEffect(() => {
    if (time === "upcoming") return;
    let current = true;
    void tasksAPI.cycleDays(place, id).then(
      ({ days }) => {
        if (current) setRead({ id, days });
      },
      // The rest of the column says enough without its graph.
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [place, id, time, task_count, started_count, done_count]);
  const days = read?.id === id ? read.days : [];
  const manage = Boolean(s.teams.find((team) => team.id === cycle.team_id)?.can_manage);
  const usual = cycleCapacity(work.cycles, cycle.team_id);
  const change = (next: TeamCycleChange) =>
    void tasksAPI
      .updateCycle(place, id, next)
      .then(() => work.reload(["cycles"]), failed("The cycle couldn't be changed."));
  return (
    <div className="flex min-w-0 flex-col gap-3">
      {manage ? (
        <Input
          key={`${id}:${cycle.description ?? ""}`}
          variant="bare"
          defaultValue={cycle.description ?? ""}
          placeholder="Add a description…"
          aria-label="Description"
          className="-mx-1.5"
          maxLength={2000}
          onBlur={(event) => {
            const description = event.target.value.trim();
            if (description !== (cycle.description ?? "")) change({ description });
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter" || event.key === "Escape") event.currentTarget.blur();
          }}
        />
      ) : cycle.description ? (
        <Text size="control" tone="muted" wrap>
          {cycle.description}
        </Text>
      ) : null}
      {days.length ? <CycleChart days={days} length={cycleLength(cycle)} /> : null}
      <RowGroup>
        <ListRow
          leading={CalendarDays}
          label="Last day"
          trailing={
            manage && time !== "past" ? (
              <TaskDatePicker
                label="Last day"
                placeholder="Set the last day…"
                value={cycle.ends_on}
                min={cycle.starts_on}
                onChange={(ends_on) => {
                  if (ends_on && ends_on !== cycle.ends_on) change({ ends_on });
                }}
                trigger={
                  <TaskChip label="Last day">
                    <Text size="meta" tone="muted">
                      {plainDay(cycle.ends_on)}
                    </Text>
                  </TaskChip>
                }
              />
            ) : (
              <Text size="meta" tone="muted">
                {plainDay(cycle.ends_on)}
              </Text>
            )
          }
        />
        {usual === undefined || time === "past" ? null : (
          <ListRow
            leading={Gauge}
            label="Usually finished"
            trailing={
              <Text
                size="meta"
                tone={task_count > usual ? "waiting" : "muted"}
                className="tabular-nums"
              >
                {usual === 1 ? "1 task" : `${usual} tasks`}
              </Text>
            }
          />
        )}
      </RowGroup>
    </div>
  );
}
