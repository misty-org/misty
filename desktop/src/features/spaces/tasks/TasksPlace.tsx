import type { ReactNode } from "react";
import { EmptyState, PaneLoading } from "@misty/ui";
import type { SpaceTeam } from "@misty/work/tasks/task_types";
import { TaskBreakdown } from "./TaskBreakdown";
import { TaskListPage } from "./TaskListPage";
import { TaskPage, TaskPanel } from "./TaskPanel";
import type { StartRepositoryWorkspace } from "./ProjectRepositoryViews";
import { TaskViewBar } from "./TaskViewBar";
import type { taskViews } from "./TaskViewSetup";
import { TasksHeader, trailOf } from "./TasksHeader";
import { CyclesPage } from "./places/CyclesPage";
import { HomePage } from "./places/HomePage";
import { InboxPage } from "./places/InboxPage";
import { LabelsPage } from "./places/LabelsPage";
import { PlaceFrame } from "./places/PlaceFrame";
import { ProjectPage } from "./places/ProjectPage";
import { ProjectsPage } from "./places/ProjectsPage";
import { RepositoryPage } from "./places/RepositoryPage";
import { TeamsPage } from "./places/TeamsPage";
import { ViewsPage } from "./places/ViewsPage";
import { useProjectCheckout } from "./project_repository_store";
import type { TaskPageActions } from "./use_task_page_actions";
import type { TaskPageGroups } from "./use_task_page_groups";
import type { TasksPageState } from "./use_tasks_page_state";

/** Whatever the page is at: an open task, a list of them, or one of the pages about them. */
export function TasksPlace({
  s,
  g,
  a,
  views,
  lead,
  touch,
  calendarSlot,
  onExternalIssues,
  startRepositoryWorkspace,
  onLink,
}: {
  s: TasksPageState;
  g: TaskPageGroups;
  a: TaskPageActions;
  views: ReturnType<typeof taskViews>;
  lead: ReactNode;
  touch: boolean;
  calendarSlot: HTMLElement | null;
  onExternalIssues?(): void;
  startRepositoryWorkspace?: StartRepositoryWorkspace;
  /** Links a repository to a team that has none. */
  onLink(team: SpaceTeam): void;
}) {
  const { scope, team, openTask, pageTask, go, list } = s;
  const { menu, viewProps } = views;
  const checkout = useProjectCheckout(team?.id);

  const search = (words?: string) => {
    if (words) s.setFilter({ ...s.filter, query: words });
    s.setSearching(true);
    window.requestAnimationFrame(() => s.search.current?.focus());
  };
  const filtering = {
    filter: s.filter,
    from: s.filterFrom,
    tasks: s.viewTasks,
    people: s.people.everyone,
    setups: s.data.setups,
    onFilter: s.setFilter,
  };
  const side = () => {
    if (openTask) {
      const close = () => s.setOpenId(null);
      return {
        id: "task",
        label: "Resize task details",
        width: 480,
        minWidth: 340,
        narrow: "cover" as const,
        onClose: close,
        content: (
          <TaskPanel
            key={openTask.id}
            {...viewProps(openTask)}
            onClose={close}
            onOpenPage={(task) => {
              s.setPageId(task.id);
              close();
            }}
          />
        ),
      };
    }
    if (!s.breakdown) return null;
    return {
      id: "breakdown",
      label: "Resize the breakdown",
      width: 380,
      minWidth: 280,
      narrow: "cover" as const,
      onClose: () => s.setBreakdown(false),
      content: <TaskBreakdown s={s} />,
    };
  };

  if (pageTask) {
    const from = trailOf(s).at(-1)?.label ?? "Tasks";
    return (
      <TaskPage
        key={pageTask.id}
        {...viewProps(pageTask)}
        lead={touch ? null : lead}
        from={from}
        onClose={() => s.setPageId(null)}
        onBack={() => s.setPageId(null)}
        onTeam={(id) => go({ kind: "team", id })}
      />
    );
  }
  if (s.listing)
    return (
      <TaskListPage
        s={s}
        g={g}
        a={a}
        lead={lead}
        menu={menu}
        filtering={filtering}
        onSearch={search}
        calendarSlot={calendarSlot}
        end={side()}
        touch={touch}
      />
    );
  const page = { s, a, lead };
  switch (scope.kind) {
    case "inbox":
      return <InboxPage {...page} viewProps={viewProps} />;
    case "home":
    case "team_home":
      return <HomePage {...page} menu={menu} />;
    case "projects":
    case "team_projects":
      return <ProjectsPage {...page} />;
    case "views":
    case "team_views":
      return <ViewsPage {...page} />;
    case "teams":
    case "settings":
      return <TeamsPage {...page} />;
    case "labels":
      return <LabelsPage {...page} />;
    case "cycles":
      return <CyclesPage {...page} />;
    case "project":
      return (
        <ProjectPage
          {...page}
          tabs={
            <TaskViewBar key="views" s={s} filtering={filtering} onSearch={search} tools={false} />
          }
        />
      );
    case "view":
      return list.view ? <ProjectsPage {...page} /> : <PaneLoading label="Loading view" />;
    case "reviews":
    case "repository":
      if (team && !team.repository_url && !checkout)
        return (
          <PlaceFrame
            label="Repository"
            fill
            toolbar={[<TasksHeader key="header" s={s} lead={lead} />]}
          >
            <EmptyState
              title="No repository yet"
              action={
                team.can_manage
                  ? { label: "Link a repository", onClick: () => onLink(team) }
                  : undefined
              }
            />
          </PlaceFrame>
        );
      return (
        <RepositoryPage
          s={s}
          lead={lead}
          onExternalIssues={onExternalIssues}
          startRepositoryWorkspace={startRepositoryWorkspace}
          onTaskCreated={(taskId, spaceId) => a.openById(taskId, spaceId)}
        />
      );
    default:
      return null;
  }
}
