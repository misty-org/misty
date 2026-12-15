import { useState, type ReactNode } from "react";
import {
  CalendarDays,
  ChartGantt,
  CircleDot,
  Copy,
  GitCommitHorizontal,
  GitPullRequest,
  Kanban,
  List,
  ListTodo,
  Pencil,
  Plus,
  SlidersHorizontal,
  Trash2,
} from "lucide-react";
import {
  Button,
  FramedBar,
  IconButton,
  MenuItem,
  MenuSeparator,
  PullTab,
  PullTabBar,
  RenameItemDialog,
  SearchField,
  notify,
} from "@misty/ui";
import { TaskBulkBar } from "./TaskBulkBar";
import { MobileBackSlot } from "@/shared/platform/MobileSurface";
import { TaskDisplayMenu } from "./TaskDisplayMenu";
import { TaskFilterMenu } from "./TaskFilters";
import type { ProjectView, TaskLayout } from "./task_display";
import type { TasksPageState } from "./use_tasks_page_state";
import type { TaskPageGroups } from "./use_task_page_groups";
import type { TaskPageActions } from "./use_task_page_actions";
import type { ProjectRepoSurface } from "./ProjectRepositoryViews";

export type ProjectSurface = "tasks" | ProjectRepoSurface;

const layoutIcon: Record<TaskLayout, typeof List> = {
  list: List,
  board: Kanban,
  calendar: CalendarDays,
  timeline: ChartGantt,
};

export function TasksToolbar({
  s,
  g,
  a,
  nav,
  onPreferences,
  surface = "tasks",
  onSurfaceChange,
}: {
  s: TasksPageState;
  g: TaskPageGroups;
  a: TaskPageActions;
  nav: ReactNode;
  onPreferences?: () => void;
  surface?: ProjectSurface;
  onSurfaceChange?: (next: ProjectSurface) => void;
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
    setPageId,
    setScope,
    projectViews,
    displayOpen,
    setDisplayOpen,
    search,
    inScope,
    updateDisplay,
    resetDisplay,
    display,
    layout,
    project,
    projects,
    startTask,
  } = s;
  const { setup } = g;
  const { change, pickedTasks, bulk, bulkDelete, scopeFields } = a;
  const [renaming, setRenaming] = useState<ProjectView | null>(null);
  const scopedTasks = data.tasks.filter(inScope);
  const openView = (id: string) => {
    setPageId(null);
    setPicked([]);
    projectViews.select(id);
    if (project) setScope({ kind: "project", id: project.id });
  };
  const changeLayout = (next: TaskLayout) => {
    setPageId(null);
    setPicked([]);
    projectViews.setLayout(next);
    if (project) setScope({ kind: "project", id: project.id });
  };
  if (pickedTasks.length)
    return (
      <TaskBulkBar
        count={pickedTasks.length}
        people={people}
        labels={data.labels}
        backlog={pickedTasks.every((task) => task.status === "backlog")}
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
    );
  return (
    <div className="flex min-w-0 flex-col">
      <FramedBar
        start={
          <div className="flex min-w-0 items-center gap-2">
            <MobileBackSlot />
            {nav}
          </div>
        }
      >
        {project && onSurfaceChange ? (
          <div role="group" aria-label="Project sections" className="flex items-center gap-0.5">
            <IconButton
              label="Tasks"
              variant={surface === "tasks" ? "secondary" : "quiet"}
              aria-pressed={surface === "tasks"}
              onClick={() => onSurfaceChange("tasks")}
            >
              <ListTodo />
            </IconButton>
            <IconButton
              label="Issues"
              variant={surface === "issues" ? "secondary" : "quiet"}
              aria-pressed={surface === "issues"}
              onClick={() => onSurfaceChange("issues")}
            >
              <CircleDot />
            </IconButton>
            <IconButton
              label="Pull requests"
              variant={surface === "prs" ? "secondary" : "quiet"}
              aria-pressed={surface === "prs"}
              onClick={() => onSurfaceChange("prs")}
            >
              <GitPullRequest />
            </IconButton>
            <IconButton
              label="Commits"
              variant={surface === "commits" ? "secondary" : "quiet"}
              aria-pressed={surface === "commits"}
              onClick={() => onSurfaceChange("commits")}
            >
              <GitCommitHorizontal />
            </IconButton>
          </div>
        ) : null}
        {onPreferences ? (
          <IconButton label="Preferences" onClick={onPreferences}>
            <SlidersHorizontal />
          </IconButton>
        ) : null}
        {projects.length ? (
          <Button variant="primary" onClick={() => startTask()}>
            New task
          </Button>
        ) : null}
      </FramedBar>
      {surface === "tasks" ? (
        <>
          <PullTabBar
            label="Project views"
            trailing={
              <PullTab
                label="New view"
                icon={Plus}
                onSelect={() => {
                  setPageId(null);
                  setPicked([]);
                  projectViews.create(layout);
                  if (project) setScope({ kind: "project", id: project.id });
                }}
              />
            }
          >
            {projectViews.views.map((item) => (
              <PullTab
                key={item.id}
                active={item.id === projectViews.activeView.id}
                icon={layoutIcon[item.layout]}
                label={item.name}
                onSelect={() => openView(item.id)}
                onDoubleClick={() => setRenaming(item)}
                menuLabel={`${item.name} options`}
                menu={
                  <>
                    <MenuItem icon={Pencil} label="Rename" onSelect={() => setRenaming(item)} />
                    <MenuItem
                      icon={Copy}
                      label="Duplicate"
                      onSelect={() => projectViews.duplicate(item.id)}
                    />
                    {projectViews.views.length > 1 ? (
                      <>
                        <MenuSeparator />
                        <MenuItem
                          icon={Trash2}
                          label="Delete"
                          danger
                          onSelect={() => projectViews.remove(item.id)}
                        />
                      </>
                    ) : null}
                  </>
                }
              />
            ))}
          </PullTabBar>
          <FramedBar
            size="tools"
            start={
              <SearchField
                ref={search}
                framed
                containerClassName="w-full"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                onClear={() => setQuery("")}
                placeholder="Filter by keyword or by field"
                aria-label="Filter by keyword or by field"
                maxLength={256}
              />
            }
          >
            <TaskFilterMenu
              filter={filter}
              tasks={scopedTasks}
              people={people}
              labels={data.labels}
              me={me}
              fields={scopeFields}
              onFilter={setFilter}
            />
            <TaskDisplayMenu
              display={display}
              layout={layout}
              fields={setup?.fields ?? []}
              open={displayOpen}
              onOpenChange={setDisplayOpen}
              onLayoutChange={changeLayout}
              onChange={updateDisplay}
              onReset={resetDisplay}
            />
          </FramedBar>
        </>
      ) : null}
      {renaming ? (
        <RenameItemDialog
          key={renaming.id}
          title="Rename view"
          initialName={renaming.name}
          onConfirm={async (name) => {
            projectViews.rename(renaming.id, name);
          }}
          onClose={() => setRenaming(null)}
        />
      ) : null}
    </div>
  );
}
