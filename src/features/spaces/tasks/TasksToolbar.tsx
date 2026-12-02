import { CalendarDays, ChartGantt, Kanban, List, Plus } from "lucide-react";
import { Button, ChoiceGroup, FramedBar, SearchField, ToolbarDivider, notify } from "@misty/ui";
import { TaskBulkBar } from "./TaskBulkBar";
import { TaskDisplayMenu } from "./TaskDisplayMenu";
import { TaskFilterMenu } from "./TaskFilters";
import { type TaskLayout } from "./task_display";
import type { TasksPageState } from "./use_tasks_page_state";
import type { TaskPageGroups } from "./use_task_page_groups";
import type { TaskPageActions } from "./use_task_page_actions";

const layoutIcons: { value: TaskLayout; label: string; icon: typeof List }[] = [
  { value: "list", label: "List", icon: List },
  { value: "board", label: "Board", icon: Kanban },
  { value: "calendar", label: "Calendar", icon: CalendarDays },
  { value: "timeline", label: "Timeline", icon: ChartGantt },
];

export function TasksToolbar({
  s,
  g,
  a,
}: {
  s: TasksPageState;
  g: TaskPageGroups;
  a: TaskPageActions;
}) {
  const {
    me,
    data,
    people,
    query,
    setQuery,
    filter,
    setFilter,
    setPicked,
    displayOpen,
    setDisplayOpen,
    search,
    projects,
    backlog,
    inScope,
    startTask,
    updateDisplay,
    resetDisplay,
    display,
  } = s;
  const { setup } = g;
  const { change, pickedTasks, bulk, bulkDelete, scopeFields } = a;
  return pickedTasks.length ? (
    <TaskBulkBar
      count={pickedTasks.length}
      people={people}
      labels={data.labels}
      backlog={backlog}
      canManage={pickedTasks.every((task) => task.can_manage)}
      onChange={bulk}
      onAddLabel={(labelId) =>
        void Promise.all(
          pickedTasks
            .filter((task) => !task.label_ids.includes(labelId))
            .map((task) => change(task, { label_ids: [...task.label_ids, labelId] })),
        ).then(
          () => notify({ message: `Label added to ${pickedTasks.length} tasks` }),
          () => undefined,
        )
      }
      onArchive={() => bulk({ archived: true })}
      onDelete={bulkDelete}
      onClear={() => setPicked([])}
    />
  ) : (
    <FramedBar
      start={
        backlog ? null : (
          <ChoiceGroup
            label="View"
            track="bare"
            value={display.layout}
            onChange={(layout) => updateDisplay({ layout })}
            options={layoutIcons.map((item) => ({
              value: item.value,
              label: item.label,
              icon: item.icon,
            }))}
          />
        )
      }
    >
      <div className="w-80 min-w-0 shrink">
        <SearchField
          ref={search}
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder="Search tasks"
          aria-label="Search tasks"
          maxLength={256}
        />
      </div>
      <TaskFilterMenu
        filter={filter}
        tasks={data.tasks.filter(inScope)}
        people={people}
        labels={data.labels}
        me={me}
        fields={scopeFields}
        hideStatus={backlog}
        onFilter={setFilter}
      />
      <TaskDisplayMenu
        display={display}
        backlog={backlog}
        fields={setup?.fields ?? []}
        open={displayOpen}
        onOpenChange={setDisplayOpen}
        onChange={updateDisplay}
        onReset={resetDisplay}
      />
      {projects.length ? (
        <>
          <ToolbarDivider />
          <Button variant="primary" icon={Plus} onClick={() => startTask()}>
            New task
          </Button>
        </>
      ) : null}
    </FramedBar>
  );
}
