import { useCallback, type ReactNode } from "react";
import { Button, FramedPage, MenuItem, type FramedPageColumn } from "@misty/ui";
import { Check, CopyCheck, RefreshCw, Settings2, X } from "lucide-react";
import { isBuiltInView } from "@misty/work/tasks/task_display";
import { filterCount } from "@misty/work/tasks/task_view";
import type { SpaceTask } from "@misty/work/tasks/task_types";
import { TaskFilterBar } from "./TaskFilterBar";
import type { TaskFilterProps } from "./TaskFilterMenu";
import { TaskSelection } from "./TaskSelection";
import { TasksBody } from "./TasksBody";
import { TasksCalendar } from "./TasksCalendar";
import { TasksHeader } from "./TasksHeader";
import { TaskViewBar, TaskViewTools } from "./TaskViewBar";
import { TeamMenuItems } from "./TasksSidebarTeams";
import { ViewMenuItems } from "./ViewMenu";
import { ProjectMenuItems } from "./places/ProjectMenu";
import type { TaskPageActions } from "./use_task_page_actions";
import type { TaskPageGroups } from "./use_task_page_groups";
import type { TasksPageState } from "./use_tasks_page_state";

/** What the menu beside the list's name offers. */
function ListMenu({ s, a }: { s: TasksPageState; a: TaskPageActions }) {
  const { scope, list, team } = s;
  if (list.saved) return <ViewMenuItems s={s} view={list.saved} />;
  if (list.project) return <ProjectMenuItems s={s} a={a} project={list.project} />;
  if (scope.kind === "team" && team) return <TeamMenuItems s={s} team={team} />;
  if ((scope.kind === "cycle" || scope.kind === "triage") && team)
    return (
      <>
        {scope.kind === "cycle" ? (
          <MenuItem
            icon={RefreshCw}
            label="All cycles"
            onSelect={() => s.go({ kind: "cycles", id: team.id })}
          />
        ) : null}
        <MenuItem
          icon={Settings2}
          label="Team settings"
          onSelect={() => s.go({ kind: "settings", id: team.id })}
        />
      </>
    );
  return null;
}
const hasMenu = ({ scope, list, team }: TasksPageState) =>
  Boolean(
    list.saved ||
    list.project ||
    (team && (scope.kind === "team" || scope.kind === "cycle" || scope.kind === "triage")),
  );

/** What to do with the task in hand while triaging, where the keys for it can be read too. */
function TriageTools({ s, a }: { s: TasksPageState; a: TaskPageActions }) {
  if (s.scope.kind !== "triage" || !a.targets.length) return null;
  const { targets } = a;
  return (
    <>
      <Button
        variant="secondary"
        icon={Check}
        onClick={() => a.changeTargets(targets, () => ({ status: "todo" }))}
      >
        Accept
      </Button>
      <Button
        variant="quiet"
        icon={X}
        onClick={() => a.changeTargets(targets, () => ({ status: "canceled" }))}
      >
        Decline
      </Button>
      <Button variant="quiet" icon={CopyCheck} onClick={() => s.setCommanding("duplicate")}>
        Duplicate
      </Button>
    </>
  );
}

/** A list of tasks, in the layout its view asks for. */
export function TaskListPage({
  s,
  g,
  a,
  lead,
  menu,
  filtering,
  onSearch,
  calendarSlot,
  end,
  touch,
}: {
  s: TasksPageState;
  g: TaskPageGroups;
  a: TaskPageActions;
  lead?: ReactNode;
  menu(task: SpaceTask): ReactNode;
  filtering: TaskFilterProps;
  onSearch(words?: string): void;
  /** The place in the sidebar for the calendar's month and lists. */
  calendarSlot: HTMLElement | null;
  end: FramedPageColumn | null;
  touch: boolean;
}) {
  const { scrolled, list, scope } = s;
  const viewBar = { s, filtering, onSearch };
  // One list with nothing beside it has no tabs, so its tools stand in the bar on top.
  const alone = !touch && list.tabs.length === 1;
  const narrowing = s.searching || Boolean(s.filter.query) || filterCount(s.filter) > 0;
  const toolbar = [
    <TasksHeader
      key="header"
      s={s}
      lead={lead}
      menu={hasMenu(s) ? <ListMenu s={s} a={a} /> : undefined}
    >
      <TriageTools s={s} a={a} />
      {alone ? <TaskViewTools {...viewBar} /> : null}
    </TasksHeader>,
    narrowing || !alone ? (
      <div key="views" className="flex min-w-0 flex-col">
        {alone ? null : <TaskViewBar {...viewBar} />}
        {narrowing ? (
          <TaskFilterBar
            {...filtering}
            search={s.search}
            searching={s.searching}
            onSearching={s.setSearching}
            onSave={isBuiltInView(s.view.id) ? s.startView : undefined}
          />
        ) : null}
      </div>
    ) : null,
  ];
  // Closing a task goes back to where its list was left.
  const where = [s.place, scope.kind, "id" in scope ? scope.id : "", s.view.id].join();
  const scroller = useCallback(
    (main: HTMLElement | null) => {
      if (main) main.scrollTop = scrolled.current.list === where ? scrolled.current.top : 0;
    },
    [where, scrolled],
  );
  if (s.layout === "calendar")
    return (
      <TasksCalendar
        s={s}
        a={a}
        toolbar={toolbar}
        toolbarLine={!toolbar[1]}
        sidebarSlot={touch ? null : calendarSlot}
        end={end}
      />
    );
  return (
    <FramedPage autoSaveId="tasks" toolbar={toolbar} toolbarLine={!toolbar[1]} end={end}>
      <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
        <main
          ref={scroller}
          tabIndex={-1}
          aria-label="Tasks"
          onScroll={(event) => {
            if (event.target === event.currentTarget)
              scrolled.current = { list: where, top: event.currentTarget.scrollTop };
          }}
          className={
            s.layout === "list"
              ? "relative min-h-0 min-w-0 flex-1 overflow-y-auto outline-none"
              : "relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden outline-none"
          }
        >
          <TasksBody s={s} g={g} a={a} menu={menu} />
        </main>
        <TaskSelection s={s} count={a.pickedTasks.length} />
      </div>
    </FramedPage>
  );
}
