import { useEffect } from "react";
import { ErrorState, FramedPage, PaneLoading, notify } from "@misty/ui";
import type { Space } from "@/features/spaces/api/dto/core";
import { NewProjectDialog } from "./NewProjectDialog";
import { ProjectStarters } from "./ProjectStarters";
import { ProjectSettings } from "./ProjectSettings";
import { LabelsPage } from "./LabelsPage";
import { NewTaskDialog } from "./NewTaskDialog";
import { TaskPage, TaskPanel } from "./TaskPanel";
import { TasksRail, rememberedProject, scopeKey } from "./TasksRail";
import { projectArtifacts, projectBranches, projectMemory, projectSharedChats } from "./project_ports";
import { TaskMenuItems } from "./TaskMenus";
import { ProjectJumpDialog, TaskShortcutsDialog } from "./TaskShortcuts";
import { tasksAPI } from "./tasks_api";
import { type SpaceTask } from "./task_types";
import { useTasksPageState } from "./use_tasks_page_state";
import { useTaskPageGroups } from "./use_task_page_groups";
import { useTaskPageActions } from "./use_task_page_actions";
import { taskPageKeys } from "./task_page_keys";
import { TasksToolbar } from "./TasksToolbar";
import { TasksBody } from "./TasksBody";
import { ArchiveDialog } from "./TaskArchiveDialog";

export function TasksPage({ spaceId }: { spaceId: string; space: Space }) {
  const s = useTasksPageState(spaceId);
  const g = useTaskPageGroups(s);
  const a = useTaskPageActions(s, g);
  const onPageKeyDown = taskPageKeys(s, g, a);
  const {
    me,
    data,
    people,
    confirm,
    dialog,
    scope,
    setScope,
    view,
    setView,
    setOpenId,
    setPageId,
    setFocusId,
    setPicked,
    creating,
    setCreating,
    makingProject,
    setMakingProject,
    archiving,
    setArchiving,
    showingKeys,
    setShowingKeys,
    jumping,
    setJumping,
    root,
    projects,
    wholePage,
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
  const tool = scope.kind === "tool" ? scope : null;
  const Tool = tool
    ? {
        branches: projectBranches,
        artifacts: projectArtifacts,
        memory: projectMemory,
        shared: projectSharedChats,
      }[
        tool.tool
      ].maybe()
    : undefined;

  return (
    <div ref={root} className="contents" onKeyDown={onPageKeyDown}>
      <FramedPage
        autoSaveId="tasks"
        header={
          pageTask || settingsProject || wholePage ? undefined : <TasksToolbar s={s} g={g} a={a} />
        }
        start={{
          id: "tasks-rail",
          label: "Resize the rail",
          width: 220,
          minWidth: 180,
          maxWidth: 320,
          keep: true,
          content: (
            <TasksRail
              spaceId={spaceId}
              scope={scope}
              projects={data.projects}
              onScope={(next) => {
                setScope(next);
                if (next.kind !== "project") setView("tasks");
                setPicked([]);
                setFocusId(null);
              }}
              onNewProject={() => setMakingProject(true)}
              onConfirm={confirm}
              view={view}
              onView={(next) => {
                setView(next);
                setPicked([]);
              }}
              icons={Object.fromEntries(data.setups.map((item) => [item.project_id, item.icon]))}
            />
          ),
        }}
        end={
          openTask && !pageTask
            ? {
                id: "tasks-open",
                label: "Resize the task",
                width: 520,
                minWidth: 360,
                maxWidth: 720,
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
      >
        <main
          tabIndex={-1}
          aria-label="Projects"
          data-scope={scopeKey(scope)}
          className={
            pageTask || settingsProject || wholePage || layout !== "list"
              ? "flex min-h-0 min-w-0 flex-1 flex-col outline-none"
              : "min-h-0 min-w-0 flex-1 overflow-y-auto outline-none"
          }
        >
          {scope.kind === "home" &&
          ((data.tasksError && !data.tasksReady) || (data.projectsError && !data.projectsReady)) ? (
            <ErrorState
              title="Projects couldn't load"
              action={{ label: "Try again", onClick: data.retry }}
            />
          ) : scope.kind === "home" && (!data.tasksReady || !data.projectsReady) ? (
            <PaneLoading label="Loading projects" />
          ) : scope.kind === "home" ? (
            <ProjectStarters
              spaceId={spaceId}
              title="Start your first project"
              onNewProject={() => setMakingProject(true)}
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
          ) : settingsProject ? (
            <ProjectSettings
              spaceId={spaceId}
              project={settingsProject}
              setup={data.setups.find((item) => item.project_id === settingsProject.id)}
              tasks={allKnown.filter((task) => task.project_id === settingsProject.id)}
              labels={data.labels}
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
          ) : pageTask ? (
            <TaskPage
              key={pageTask.id}
              {...viewProps(pageTask)}
              onClose={() => setPageId(null)}
              onBack={() => setPageId(null)}
            />
          ) : (
            <TasksBody s={s} g={g} a={a} menu={menu} />
          )}
        </main>
      </FramedPage>
      {creating ? (
        <NewTaskDialog
          spaceId={spaceId}
          start={creating}
          projects={data.projects}
          setups={data.setups}
          people={people}
          labels={data.labels}
          onClose={() => setCreating(null)}
          onCreated={(task) => {
            setFocusId(task.id);
            if (task.assignee_agent_id) giveToAgent(task);
            if (creating.parent) setOpenId(creating.parent.id);
          }}
        />
      ) : null}
      {makingProject ? (
        <NewProjectDialog
          spaceId={spaceId}
          onClose={() => setMakingProject(false)}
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
