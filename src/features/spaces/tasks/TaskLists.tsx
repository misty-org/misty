// Adapted from Orca task-page/SourceBar, RepositoryScope and ListChrome.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { type ReactNode, useEffect, useState } from "react";
import { CircleDot, Plus, RefreshCw } from "lucide-react";
import {
  Button,
  ActionBar,
  ChoiceGroup,
  ErrorState,
  OptionSelect,
  PaneLoading,
  TaskStatusMark,
  Text,
  WorkbenchItems,
  type WorkbenchItem,
  taskPriorityName,
  taskStatusName,
} from "@misty/ui";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import type { ProjectRepositoryViews, StartRepositoryWorkspace } from "./ProjectRepositoryViews";
import type { WorkbenchTrackerInbox } from "./WorkbenchTrackerInbox";
import { spaceTasksPath } from "./tasks_route";
import { tasksAPI } from "./tasks_api";
import type { SpaceProject, SpaceTask } from "./task_types";
import { useTasksData } from "./use_tasks";
import { useProjectRepositoryStore } from "./project_repository_store";
import { useSpaceCan } from "@/features/spaces/roles/use_space_roles";

function open(spaceId: string, query: Record<string, string>) {
  requestOpenRoute(spaceTasksPath(spaceId, new URLSearchParams(query)), false);
}

type Source = "misty" | "issues" | "prs";
export type WorkbenchTasksProps = {
  active?: boolean;
  trackers?: {
    ProjectRepositoryViews: typeof ProjectRepositoryViews;
    WorkbenchTrackerInbox: typeof WorkbenchTrackerInbox;
  };
  spaceId: string;
  hideSpaceSelect?: boolean;
  onSelectSpace?(spaceId: string): void;
  startRepositoryWorkspace?: StartRepositoryWorkspace;
  onExternalIssues?(): void;
  workspaceFor?(task: {
    id: string;
    projectId: string;
    key: string;
    title: string;
  }): WorkbenchItem["workspace"];
};

export function GlobalWorkbenchTasksPage(props: Omit<WorkbenchTasksProps, "spaceId">) {
  const { ProjectRepositoryViews, WorkbenchTrackerInbox } = props.trackers ?? {};
  const spaces = useSpacesStore((s) => s.spaces);
  const [spaceFilter, setSpaceFilter] = useState("");
  const [source, setSource] = useState<Source>("misty");
  const [refresh, setRefresh] = useState(0);
  const [state, setState] = useState<{
    ready: boolean;
    error: boolean;
    projects: SpaceProject[];
    tasks: SpaceTask[];
  }>({ ready: false, error: false, projects: [], tasks: [] });
  const ids = spaces.map((s) => s.id).join(",");

  useEffect(() => {
    let active = true;
    if (spaceFilter || props.active === false) return;
    const list = ids ? ids.split(",") : [];
    if (!list.length) {
      setState({ ready: true, error: false, projects: [], tasks: [] });
      return;
    }
    setState((prev) => ({ ...prev, error: false }));
    void Promise.all(
      list.map(async (spaceId) => {
        const [projRes, taskRes] = await Promise.all([
          tasksAPI.projects(spaceId),
          tasksAPI.openTasks(spaceId),
        ]);
        return { projects: projRes.projects ?? [], tasks: taskRes.tasks ?? [] };
      }),
    )
      .then((results) => {
        if (!active) return;
        setState({
          ready: true,
          error: false,
          projects: results.flatMap((r) => r.projects).filter((p) => !p.archived_at),
          tasks: results.flatMap((r) => r.tasks).filter((t) => !t.archived_at),
        });
      })
      .catch(() => {
        if (!active) return;
        setState((prev) => ({ ...prev, ready: true, error: true }));
      });
    return () => {
      active = false;
    };
  }, [ids, spaceFilter, refresh, props.active]);
  useEffect(() => {
    if (spaceFilter && !spaces.some((item) => item.id === spaceFilter)) setSpaceFilter("");
  }, [spaces, spaceFilter]);

  const personal = spaces.find((s) => s.is_personal) ?? spaces[0];
  const canCreate = useSpaceCan(personal?.id ?? "", "projects.create");
  const spaceSelect = (
    <OptionSelect
      aria-label="Space"
      value={spaceFilter}
      onValueChange={setSpaceFilter}
      options={[
        { value: "", label: "All Spaces" },
        ...spaces.map((s) => ({ value: s.id, label: s.is_personal ? "Personal" : s.name })),
      ]}
    />
  );
  if (spaceFilter) {
    return (
      <SingleSpaceWorkbenchTasksPage {...props} spaceId={spaceFilter} spaceSelect={spaceSelect} />
    );
  }
  const spaceNames = new Map(spaces.map((s) => [s.id, s.is_personal ? "Personal" : s.name]));
  const projectNames = new Map(state.projects.map((p) => [p.id, p.name]));
  const trackerSpace = personal?.id ?? "";
  return (
    <main
      aria-label="Tasks"
      className="@container/tasks flex min-h-0 min-w-0 flex-1 flex-col gap-3 overflow-hidden p-4"
    >
      <div className="flex min-w-0 items-center gap-2">
        {!props.hideSpaceSelect && (
          <Text size="page" weight="semibold" className="mr-auto shrink-0">
            Tasks
          </Text>
        )}
        <ActionBar
          label="Task actions"
          width="content"
          className="ml-auto justify-end"
          items={[
            {
              id: "refresh",
              label: "Refresh tasks",
              icon: RefreshCw,
              priority: 1,
              onSelect: () => setRefresh((v) => v + 1),
            },
            ...(props.onExternalIssues
              ? [
                  {
                    id: "trackers",
                    label: "Linear and Jira issues",
                    icon: CircleDot,
                    priority: 0,
                    onSelect: props.onExternalIssues,
                  },
                ]
              : []),
            ...(personal && canCreate
              ? [
                  {
                    id: "create",
                    label: "New board",
                    icon: Plus,
                    priority: 2,
                    variant: "primary" as const,
                    onSelect: () => open(personal.id, { newProject: "1" }),
                  },
                ]
              : []),
          ]}
        />
      </div>
      <div
        className={
          props.hideSpaceSelect
            ? "grid min-w-0 grid-cols-1 items-center gap-2"
            : "grid min-w-0 grid-cols-1 items-center gap-2 @lg/tasks:grid-cols-2"
        }
      >
        {WorkbenchTrackerInbox && (
          <ChoiceGroup
            fill
            label="Task source"
            value={source}
            onChange={setSource}
            options={[
              { value: "misty", label: "Misty" },
              { value: "issues", label: "Issues" },
              { value: "prs", label: "Pull requests" },
            ]}
          />
        )}
        {!props.hideSpaceSelect && spaceSelect}
      </div>
      {state.error ? (
        <ErrorState
          title="Couldn’t load tasks"
          action={{ label: "Retry", onClick: () => setRefresh((v) => v + 1) }}
        />
      ) : !state.ready ? (
        <PaneLoading label="Loading tasks" />
      ) : source === "misty" ? (
        <div className="min-h-0 flex-1 overflow-y-auto">
          <WorkbenchItems
            label="tasks"
            dateHeading="Updated"
            empty="No open tasks"
            rows={state.tasks.map((item) => ({
              id: item.id,
              name: item.title,
              icon: <TaskStatusMark status={item.status} bare />,
              status: taskStatusName(item.status),
              subtitle: [item.key, projectNames.get(item.project_id), spaceNames.get(item.space_id)]
                .filter(Boolean)
                .join(" — "),
              keywords: item.description,
              facets: {
                Priority: taskPriorityName(item.priority),
                Assignment: item.assignee_agent_id
                  ? "Agent"
                  : item.assignee_user_id
                    ? "Person"
                    : "Unassigned",
              },
              timestamp: Date.parse(item.updated_at),
              dateLabel: new Date(item.updated_at).toLocaleDateString(),
              onOpen: () =>
                props.onSelectSpace
                  ? props.onSelectSpace(item.space_id)
                  : open(item.space_id, { task: item.id }),
              workspace: props.workspaceFor?.({
                id: item.id,
                projectId: item.project_id,
                key: item.key,
                title: item.title,
              }),
            }))}
          />
        </div>
      ) : WorkbenchTrackerInbox &&
        ProjectRepositoryViews &&
        trackerSpace &&
        state.projects.length > 0 ? (
        <WorkbenchTrackerInbox
          spaceId={trackerSpace}
          projects={state.projects.filter((p) => p.repository_url)}
          source={source}
          refresh={refresh}
          onProject={(pid) => {
            const match = state.projects.find((p) => p.id === pid);
            if (match) setSpaceFilter(match.space_id);
          }}
          renderDetail={(current, detail) => (
            <ProjectRepositoryViews
              spaceId={current.space_id}
              project={current}
              surface={source}
              initialItem={detail}
              startRepositoryWorkspace={props.startRepositoryWorkspace}
              onOpenSettings={() =>
                open(current.space_id, { project: current.id, surface: "settings" })
              }
              onTaskCreated={(id) => open(current.space_id, { task: id })}
            />
          )}
        />
      ) : (
        <Text wrap>Select a Space or link a repository to view issues and pull requests.</Text>
      )}
    </main>
  );
}

export function SingleSpaceWorkbenchTasksPage({
  trackers,
  spaceSelect,
  spaceId,
  workspaceFor,
  startRepositoryWorkspace,
  onExternalIssues,
}: WorkbenchTasksProps & { spaceSelect?: ReactNode }) {
  const [source, setSource] = useState<Source>("misty");
  const { ProjectRepositoryViews, WorkbenchTrackerInbox } = trackers ?? {};
  const [scope, setScope] = useState<string | null>(null);
  const [refresh, setRefresh] = useState(0);
  const data = useTasksData(spaceId);
  const paths = useProjectRepositoryStore((s) => s.byProjectId);
  const create = useSpaceCan(spaceId, "projects.create");
  const projects = data.projects.filter((item) => item.space_id === spaceId && !item.archived_at);
  const choices =
    source === "misty"
      ? projects
      : projects.filter((p) => p.repository_url || (Object.hasOwn(paths, p.id) && paths[p.id]));
  const selected =
    choices.find((item) => item.id === scope) ??
    (source !== "misty" && scope !== "" && choices.length === 1 ? choices[0] : undefined);
  const names = new Map(projects.map((item) => [item.id, item.name]));
  const rows = data.tasks.filter(
    (item) =>
      item.space_id === spaceId &&
      !item.archived_at &&
      names.has(item.project_id) &&
      (!selected || selected.id === item.project_id),
  );
  const project = selected ?? projects[0];
  return (
    <main
      aria-label="Tasks"
      className="@container/tasks flex min-h-0 min-w-0 flex-1 flex-col gap-3 overflow-hidden p-4"
    >
      <div className="flex min-w-0 items-center gap-2">
        <Text size="page" weight="semibold" className="mr-auto shrink-0">
          Tasks
        </Text>
        <ActionBar
          label="Task actions"
          width="content"
          className="ml-auto justify-end"
          items={[
            {
              id: "refresh",
              label: "Refresh tasks",
              icon: RefreshCw,
              priority: 1,
              onSelect: () => {
                setRefresh((v) => v + 1);
                data.retry();
              },
            },
            ...(onExternalIssues
              ? [
                  {
                    id: "trackers",
                    label: "Linear and Jira issues",
                    icon: CircleDot,
                    priority: 0,
                    onSelect: onExternalIssues,
                  },
                ]
              : []),
            ...(source === "misty" && (project || create)
              ? [
                  {
                    id: "create",
                    label: project ? "New task" : "New project",
                    icon: Plus,
                    priority: 2,
                    variant: "primary" as const,
                    onSelect: () =>
                      open(
                        spaceId,
                        project ? { project: project.id, newTask: "1" } : { newProject: "1" },
                      ),
                  },
                ]
              : []),
          ]}
        />
      </div>
      <div className="grid min-w-0 grid-cols-1 items-center gap-2 @lg/tasks:grid-cols-2">
        {WorkbenchTrackerInbox && (
          <ChoiceGroup
            fill
            label="Task source"
            value={source}
            onChange={setSource}
            options={[
              { value: "misty", label: "Misty" },
              { value: "issues", label: "Issues" },
              { value: "prs", label: "Pull requests" },
            ]}
          />
        )}
        {spaceSelect}
        {choices.length > 0 && (
          <OptionSelect
            aria-label="Project"
            value={selected?.id ?? ""}
            onValueChange={setScope}
            options={[
              { value: "", label: "All projects" },
              ...choices.map((item) => ({ value: item.id, label: item.name })),
            ]}
          />
        )}
      </div>
      {data.projectsError || (source === "misty" && data.tasksError) ? (
        <ErrorState title="Couldn’t load tasks" action={{ label: "Retry", onClick: data.retry }} />
      ) : !data.projectsReady || (source === "misty" && !data.tasksReady) ? (
        <PaneLoading label="Loading tasks" />
      ) : source === "misty" ? (
        <div className="min-h-0 flex-1 overflow-y-auto">
          <WorkbenchItems
            label="tasks"
            dateHeading="Updated"
            empty="No open tasks"
            rows={rows.map((item) => ({
              id: item.id,
              name: item.title,
              icon: <TaskStatusMark status={item.status} bare />,
              status: taskStatusName(item.status),
              subtitle: [item.key, names.get(item.project_id)].join(" — "),
              keywords: item.description,
              facets: {
                Priority: taskPriorityName(item.priority),
                Assignment: item.assignee_agent_id
                  ? "Agent"
                  : item.assignee_user_id
                    ? "Person"
                    : "Unassigned",
              },
              timestamp: Date.parse(item.updated_at),
              dateLabel: new Date(item.updated_at).toLocaleDateString(),
              onOpen: () => open(spaceId, { task: item.id }),
              workspace: workspaceFor?.({
                id: item.id,
                projectId: item.project_id,
                key: item.key,
                title: item.title,
              }),
            }))}
          />
        </div>
      ) : WorkbenchTrackerInbox && ProjectRepositoryViews && !selected && choices.length > 0 ? (
        <WorkbenchTrackerInbox
          spaceId={spaceId}
          projects={choices}
          source={source}
          refresh={refresh}
          onProject={setScope}
          renderDetail={(current, detail) => (
            <ProjectRepositoryViews
              spaceId={spaceId}
              project={current}
              surface={source}
              initialItem={detail}
              startRepositoryWorkspace={startRepositoryWorkspace}
              onOpenSettings={() => open(spaceId, { project: current.id, surface: "settings" })}
              onTaskCreated={(id) => open(spaceId, { task: id })}
            />
          )}
        />
      ) : selected && ProjectRepositoryViews ? (
        <ProjectRepositoryViews
          key={selected.id + source}
          spaceId={spaceId}
          project={selected}
          surface={source}
          startRepositoryWorkspace={startRepositoryWorkspace}
          onOpenSettings={() => open(spaceId, { project: selected.id, surface: "settings" })}
          onTaskCreated={(id) => open(spaceId, { task: id })}
        />
      ) : (
        <div className="flex flex-col items-start gap-3">
          <Text wrap>Link a project repository to view issues and pull requests.</Text>
          {project && (
            <Button
              onClick={() =>
                open(spaceId, {
                  project: project.id,
                  surface: project.can_manage ? "settings" : "tasks",
                })
              }
            >
              Open project
            </Button>
          )}
        </div>
      )}
    </main>
  );
}
