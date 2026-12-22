import { type ReactNode, useEffect, useRef, useState } from "react";
import { ErrorState, FramedBar, FramedPage, PaneLoading, Text, notify } from "@misty/ui";
import { takeLinkedTracker } from "@/features/agents/tracker_links";
import { MobileBackSlot } from "@/shared/platform/MobileSurface";
import type { Space } from "@/features/spaces/api/dto/core";
import { spaceCan } from "@/features/spaces/roles/use_space_roles";
import { LinkRepositoryDialog, NewProjectDialog } from "./NewProjectDialog";
import { ProjectStarters } from "./ProjectStarters";
import { ProjectSettings } from "./ProjectSettings";
import { LabelsPage } from "./LabelsPage";
import { NewTaskDialog } from "./NewTaskDialog";
import { TaskPage, TaskPanel } from "./TaskPanel";
import { ProjectPicker, rememberedProject, scopeKey, type TaskScope } from "./TasksRail";
import { projectArtifacts, projectRepositoryPort } from "./project_ports";
import { TaskMenuItems } from "./TaskMenus";
import { ProjectJumpDialog, TaskShortcutsDialog } from "./TaskShortcuts";
import { tasksAPI } from "./tasks_api";
import { type SpaceTask } from "./task_types";
import { useTasksPageState } from "./use_tasks_page_state";
import { useTaskPageGroups } from "./use_task_page_groups";
import { useTaskPageActions } from "./use_task_page_actions";
import { taskPageKeys } from "./task_page_keys";
import { TasksToolbar, type ProjectSurface } from "./TasksToolbar";
import { TasksBody } from "./TasksBody";
import { ArchiveDialog } from "./TaskArchiveDialog";
import { useProjectCheckout } from "./project_repository_store";
import { ProjectRepositorySurface } from "./ProjectRepositorySurface";

export function TasksPage({
  spaceId,
  space,
  spacePicker,
  initialSearch,
}: {
  spaceId: string;
  space: Space;
  spacePicker?: ReactNode;
  initialSearch?: string;
}) {
  const s = useTasksPageState(spaceId, initialSearch);
  const g = useTaskPageGroups(s);
  const a = useTaskPageActions(s, g);
  const onPageKeyDown = taskPageKeys(s, g, a);
  const [repoSurface, setRepoSurface] = useState<ProjectSurface>("tasks");
  const [linked, setLinked] = useState<ReturnType<typeof takeLinkedTracker>>();
  const [pendingSurface, setPendingSurface] = useState<ProjectSurface | null>(null);
  const {
    me,
    data,
    people,
    confirm,
    dialog,
    scope,
    setScope,
    setView,
    setOpenId,
    setPageId,
    setFocusId,
    setPicked,
    creating,
    setCreating,
    makingProject,
    setMakingProject,
    guided,
    setGuided,
    archiving,
    setArchiving,
    showingKeys,
    setShowingKeys,
    jumping,
    setJumping,
    root,
    projects,
    wholePage,
    project,
    settingsProject,
    layout,
    allKnown,
    openTask,
    pageTask,
    candidates,
  } = s;
  const {
    giveToAgent,
    change,
    quietChange,
    taskLink,
    copy,
    remove,
    moveTo,
    duplicate,
    openById,
    createSubtask,
    step,
  } = a;
  const menu = (task: SpaceTask) => (
    <TaskMenuItems
      task={task}
      people={people}
      labels={data.labels}
      projects={data.projects}
      onChange={(next) => quietChange(task, next)}
      onCopy={copy}
      link={taskLink(task)}
      onArchive={() => quietChange(task, { archived: true })}
      onDelete={() => remove(task)}
      onDuplicate={() => duplicate(task)}
      onMove={(projectId) => moveTo(task, projectId)}
    />
  );

  const viewProps = (task: SpaceTask) => ({
    spaceId,
    task,
    projects: data.projects,
    setups: data.setups,
    people,
    labels: data.labels,
    me,
    candidates,
    onUpdate: change,
    onStep: step,
    onOpenTask: openById,
    onCreateSubtask: createSubtask,
    onMove: moveTo,
    onDelete: remove,
    onCopy: copy,
    linkOf: taskLink,
    taskKeys: () =>
      new Map(
        allKnown.map((item) => [item.key, { id: item.id, key: item.key, title: item.title }]),
      ),
    onLabelMade: () => void data.reloadLabels(),
    menu,
  });

  useEffect(() => {
    if (scope.kind !== "home" && scope.kind !== "mine") return;
    const id = rememberedProject(spaceId, data.projects);
    if (id) setScope({ kind: "project", id });
  }, [scope.kind, spaceId, data.projects, setScope]);
  useEffect(() => {
    if (!data.projectsReady) return;
    if (scope.kind !== "project" && scope.kind !== "settings" && scope.kind !== "tool") return;
    if (!data.projects.some((item) => item.id === scope.id && !item.archived_at))
      setScope({ kind: "home" });
  }, [scope, data.projects, data.projectsReady, setScope]);
  const mayCreate = spaceCan(space, "projects.create");
  const tool = scope.kind === "tool" ? scope : null;
  const Tool = tool ? { artifacts: projectArtifacts }[tool.tool].maybe() : undefined;

  const toolbarShown =
    !pageTask && (scope.kind === "mine" || (scope.kind === "project" && project !== undefined));
  const checkout = useProjectCheckout(project?.id);
  const selectSurface = (next: ProjectSurface) => {
    if (next !== "tasks" && project?.can_manage && !project.repository_url && !checkout) {
      setPendingSurface(next);
      return;
    }
    setLinked(undefined);
    setRepoSurface(next);
  };
  const noProjects = data.projectsReady && projects.length === 0;

  const onRailScope = (next: TaskScope) => {
    setPageId(null);
    setOpenId(null);
    setScope(next);
    if (next.kind !== "project") setView("tasks");
    setPicked([]);
    setFocusId(null);
  };

  const nav = (
    <>
      {spacePicker ? (
        <>
          <div className="flex min-w-0">{spacePicker}</div>
          {mayCreate || projects.length > 0 ? (
            <Text aria-hidden="true" tone="muted" className="shrink-0">
              /
            </Text>
          ) : null}
        </>
      ) : null}
      <ProjectPicker
        spaceId={spaceId}
        scope={scope}
        projects={data.projects}
        onScope={onRailScope}
        onNewProject={
          mayCreate
            ? () => {
                setGuided(false);
                setMakingProject(true);
              }
            : undefined
        }
      />
    </>
  );

  const fallbackHeader = (
    <FramedBar
      start={
        <div className="flex min-w-0 items-center gap-2">
          <MobileBackSlot />
          {nav}
        </div>
      }
    />
  );

  useEffect(() => {
    setRepoSurface("tasks");
    setPendingSurface(null);
    setLinked(undefined);
  }, [project?.id]);

  // Consume a Workbench destination once. The project picker and toolbar then
  // retain ownership of the view, even when a background reload finishes.
  const appliedDestination = useRef<string | undefined>(undefined);
  const { location, linkedTask, consumeDestination } = s;
  useEffect(() => {
    const token = JSON.stringify([spaceId, location.key, location.search]);
    if (!data.projectsReady || appliedDestination.current === token) return;
    const query = new URLSearchParams(location.search);
    const id = query.get("project");
    const requested = query.get("surface");
    const target = projects.find((item) => item.id === id && item.space_id === spaceId);
    if (!linkedTask && target) {
      const kind = requested === "settings" && target.can_manage ? "settings" : "project";
      if (scope.kind !== kind || scope.id !== target.id) {
        setOpenId(null);
        setScope({ kind, id: target.id });
        return;
      }
      setPageId(null);
      setOpenId(null);
      setFocusId(null);
      setPicked([]);
      if (query.get("newTask") === "1") setCreating({ projectId: target.id, status: "todo" });
      const repo =
        requested === "diffs" ||
        requested === "commits" ||
        requested === "issues" ||
        requested === "prs";
      const nonce = query.get("linkedItem");
      const destination = nonce ? takeLinkedTracker(nonce, spaceId, requested, target) : undefined;
      setLinked(destination);
      if (nonce && !destination) {
        notify({
          tone: "error",
          message: "This private link expired. Open it again from the original thread.",
        });
        setRepoSurface("tasks");
      } else setRepoSurface(repo && (target.repository_url || checkout) ? requested : "tasks");
    } else if (!linkedTask && mayCreate && query.get("newProject") === "1") {
      setGuided(false);
      setMakingProject(true);
    }
    appliedDestination.current = token;
    if (!linkedTask && (id || query.has("newProject"))) consumeDestination();
  }, [
    spaceId,
    location.key,
    location.search,
    location.pathname,
    consumeDestination,
    setPageId,
    setFocusId,
    setPicked,
    setCreating,
    linkedTask,
    data.projectsReady,
    projects,
    checkout,
    scope,
    mayCreate,
    setOpenId,
    setScope,
    setGuided,
    setMakingProject,
  ]);

  return (
    <div ref={root} className="contents" onKeyDown={onPageKeyDown}>
      <FramedPage
        autoSaveId="tasks"
        toolbarLine={
          noProjects || !toolbarShown || repoSurface !== "tasks" || a.pickedTasks.length > 0
        }
        end={
          openTask && !pageTask && toolbarShown && repoSurface === "tasks"
            ? {
                id: "task",
                label: "Resize task details",
                width: 480,
                minWidth: 340,
                narrow: "cover",
                onClose: () => setOpenId(null),
                content: (
                  <TaskPanel
                    key={openTask.id}
                    {...viewProps(openTask)}
                    onClose={() => setOpenId(null)}
                    onOpenPage={(task) => {
                      setPageId(task.id);
                      setOpenId(null);
                    }}
                  />
                ),
              }
            : null
        }
        toolbar={
          noProjects || !toolbarShown ? (
            fallbackHeader
          ) : (
            <>
              {a.pickedTasks.length > 0 ? fallbackHeader : null}
              <TasksToolbar
                s={s}
                g={g}
                a={a}
                nav={nav}
                surface={repoSurface}
                onSurfaceChange={projectRepositoryPort.maybe() ? selectSurface : undefined}
                onPreferences={
                  project ? () => setScope({ kind: "settings", id: project.id }) : undefined
                }
              />
            </>
          )
        }
      >
        <main
          tabIndex={-1}
          aria-label="Tasks"
          data-scope={scopeKey(scope)}
          className={
            pageTask || wholePage || layout !== "list" || (project && repoSurface !== "tasks")
              ? "relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden outline-none"
              : "relative min-h-0 min-w-0 flex-1 overflow-y-auto outline-none"
          }
        >
          {scope.kind === "home" &&
          ((data.tasksError && !data.tasksReady) || (data.projectsError && !data.projectsReady)) ? (
            <ErrorState
              title="Tasks couldn't load"
              action={{ label: "Try again", onClick: data.retry }}
            />
          ) : scope.kind === "home" && (!data.tasksReady || !data.projectsReady) ? (
            <PaneLoading label="Loading tasks" />
          ) : scope.kind === "home" ? (
            <ProjectStarters
              spaceId={spaceId}
              title={mayCreate ? "Start your first board" : "No task boards yet"}
              onNewProject={
                mayCreate
                  ? (withSteps) => {
                      setGuided(withSteps);
                      setMakingProject(true);
                    }
                  : undefined
              }
            />
          ) : tool && Tool ? (
            <Tool
              spaceId={spaceId}
              projectId={tool.id}
              role={data.projects.find((item) => item.id === tool.id)?.role}
            />
          ) : scope.kind === "labels" ? (
            <LabelsPage
              spaceId={spaceId}
              labels={data.labels}
              tasks={data.tasks}
              onChanged={() => void data.reloadLabels()}
            />
          ) : pageTask ? (
            <TaskPage
              key={pageTask.id}
              {...viewProps(pageTask)}
              onClose={() => setPageId(null)}
              onBack={() => setPageId(null)}
            />
          ) : project && repoSurface !== "tasks" ? (
            <ProjectRepositorySurface
              initialItem={
                linked?.projectId === project.id && linked.tracker.remote === project.repository_url
                  ? linked
                  : undefined
              }
              spaceId={spaceId}
              project={project}
              surface={repoSurface}
              onOpenSettings={() => setScope({ kind: "settings", id: project.id })}
              onTaskCreated={(taskId) => {
                setRepoSurface("tasks");
                setOpenId(taskId);
              }}
            />
          ) : (
            <TasksBody s={s} g={g} a={a} menu={menu} />
          )}
        </main>
      </FramedPage>
      {pendingSurface && project?.can_manage ? (
        <LinkRepositoryDialog
          key={project.id}
          spaceId={spaceId}
          project={project}
          onClose={() => setPendingSurface(null)}
          onLinked={() => {
            setRepoSurface(pendingSurface);
            setPendingSurface(null);
          }}
        />
      ) : null}
      {settingsProject ? (
        <ProjectSettings
          spaceId={spaceId}
          project={settingsProject}
          setup={data.setups.find((item) => item.project_id === settingsProject.id)}
          tasks={allKnown.filter((task) => task.project_id === settingsProject.id)}
          labels={data.labels}
          onLabelMade={() => void data.reloadLabels()}
          people={people}
          me={me}
          onDone={() => setScope({ kind: "project", id: settingsProject.id })}
          onDelete={() =>
            void confirm({
              title: `Delete ${settingsProject.name}?`,
              what: "The project and every task in it go for good.",
              onConfirm: async () => {
                await tasksAPI.deleteProject(spaceId, settingsProject.id);
                setScope({ kind: "home" });
              },
            })
          }
        />
      ) : null}
      {creating ? (
        <NewTaskDialog
          spaceId={spaceId}
          start={creating}
          projects={data.projects}
          setups={data.setups}
          people={people}
          labels={data.labels}
          onLabelMade={() => void data.reloadLabels()}
          onClose={() => setCreating(null)}
          onCreated={(task) => {
            setFocusId(task.id);
            if (task.assignee_agent_id) giveToAgent(task);
            if (creating.parent) setOpenId(creating.parent.id);
          }}
        />
      ) : null}
      {makingProject && mayCreate ? (
        <NewProjectDialog
          spaceId={spaceId}
          guided={guided}
          me={me || undefined}
          onClose={() => {
            setMakingProject(false);
            setGuided(false);
          }}
          onCreated={(made) => setScope({ kind: "project", id: made.id })}
        />
      ) : null}
      {archiving ? (
        <ArchiveDialog
          count={archiving.length}
          onArchive={async () => {
            await Promise.all(archiving.map((task) => data.update(task, { archived: true }))).then(
              () =>
                notify({
                  message: `Archived ${archiving.length} ${archiving.length === 1 ? "task" : "tasks"}`,
                }),
              () => notify({ message: "Some tasks couldn't be archived.", tone: "error" }),
            );
          }}
          onClose={() => setArchiving(null)}
        />
      ) : null}
      {dialog}
      {showingKeys ? <TaskShortcutsDialog onClose={() => setShowingKeys(false)} /> : null}
      {jumping ? (
        <ProjectJumpDialog
          projects={projects}
          setups={data.setups}
          onPick={(id) => {
            setPageId(null);
            setScope({ kind: "project", id });
          }}
          onClose={() => setJumping(false)}
        />
      ) : null}
    </div>
  );
}
