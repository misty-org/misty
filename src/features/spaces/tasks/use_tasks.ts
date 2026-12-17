import { useCallback, useEffect, useRef, useState } from "react";
import type { SpaceEvent } from "@/features/spaces/api/dto/core";
import {
  peekSpaceResource,
  refreshSpaceResource,
  setSpaceResource,
  useSpaceResource,
} from "@/features/spaces/api/space_resource";
import { spaceTaskEvent } from "@/features/spaces/list/apply_realtime_event";
import { useProjectRepositoryStore } from "./project_repository_store";
import { tasksAPI } from "./tasks_api";
import {
  taskIsOpen,
  type ProjectSetup,
  type SpaceProject,
  type SpaceTask,
  type TaskChange,
  type TaskLabel,
} from "./task_types";

const projectsKey = (spaceId: string) => `tasks:projects:${spaceId}`;
const openKey = (spaceId: string) => `tasks:open:${spaceId}`;
const labelsKey = (spaceId: string) => `tasks:labels:${spaceId}`;
const setupsKey = (spaceId: string) => `tasks:setups:${spaceId}`;

type OpenTasks = { tasks: SpaceTask[] };

const noProjects: SpaceProject[] = [];
const noTasks: SpaceTask[] = [];
const noLabels: TaskLabel[] = [];
const noSetups: ProjectSetup[] = [];

function placeTask(list: SpaceTask[], task: SpaceTask): SpaceTask[] {
  const known = list.find((item) => item.id === task.id);
  if (known && known.revision > task.revision) return list;
  const rest = list.filter((item) => item.id !== task.id);
  return taskIsOpen(task) && !task.archived_at ? [...rest, task] : rest;
}

type ClosedPages = Record<string, { tasks: SpaceTask[]; next?: string }>;

function placeClosed(pages: ClosedPages, task: SpaceTask): ClosedPages {
  let next = pages;
  for (const key of [task.project_id, ""]) {
    const page = next[key];
    if (!page) continue;
    const rest = page.tasks.filter((item) => item.id !== task.id);
    const keep = !taskIsOpen(task) && !task.archived_at;
    next = { ...next, [key]: { ...page, tasks: keep ? [task, ...rest] : rest } };
  }
  return next;
}

function placeArchived(pages: Record<string, SpaceTask[]>, task: SpaceTask) {
  let next = pages;
  for (const key of [task.project_id, ""]) {
    const page = next[key];
    if (!page) continue;
    const rest = page.filter((item) => item.id !== task.id);
    next = { ...next, [key]: task.archived_at ? [task, ...rest] : rest };
  }
  return next;
}

export function useTaskEvents(spaceId: string, onEvent: (event: SpaceEvent) => void) {
  const handler = useRef(onEvent);
  useEffect(() => {
    handler.current = onEvent;
  });
  useEffect(() => {
    const listen = (raw: Event) => {
      const event = (raw as CustomEvent<SpaceEvent>).detail;
      if (event?.space_id === spaceId) handler.current(event);
    };
    window.addEventListener(spaceTaskEvent, listen);
    return () => window.removeEventListener(spaceTaskEvent, listen);
  }, [spaceId]);
}

export async function saveProjectRepository(
  spaceId: string,
  projectId: string,
  url: string,
  branch: string,
  revision?: number,
) {
  const saved = await tasksAPI.updateProject(spaceId, projectId, {
    repository_url: url,
    repository_default_branch: branch,
    ...(revision !== undefined ? { revision } : {}),
  });
  const key = projectsKey(spaceId);
  const projects = peekSpaceResource<SpaceProject[]>(key);
  if (projects) {
    setSpaceResource(
      key,
      projects.map((item) =>
        item.id === projectId && item.revision <= saved.revision ? saved : item,
      ),
    );
  }
}

export function useTasksData(spaceId: string) {
  const projects = useProjectListResource(spaceId);
  const open = useSpaceResource<OpenTasks>(openKey(spaceId), () => tasksAPI.openTasks(spaceId));
  const labels = useSpaceResource(labelsKey(spaceId), () =>
    tasksAPI.labels(spaceId).then((result) => result.labels),
  );
  const setups = useSpaceResource(setupsKey(spaceId), () =>
    tasksAPI.setups(spaceId).then((result) => result.setups),
  );
  const [closed, setClosed] = useState<ClosedPages>({});
  const [archived, setArchived] = useState<Record<string, SpaceTask[]>>({});

  useTaskEvents(spaceId, (event) => {
    const task = event.payload.task as SpaceTask | undefined;
    if (event.type === "task.created" || event.type === "task.updated") {
      if (!task) return;
      setSpaceResource<OpenTasks>(openKey(spaceId), (previous) => ({
        tasks: placeTask(previous?.tasks ?? [], task),
      }));
      setClosed((previous) => placeClosed(previous, task));
      setArchived((previous) => placeArchived(previous, task));
      void refreshSpaceResource(projectsKey(spaceId), () =>
        tasksAPI.projects(spaceId).then((result) => result.projects),
      );
    } else if (event.type === "task.removed") {
      const id = String(event.payload.task_id ?? event.entity_id ?? "");
      setSpaceResource<OpenTasks>(openKey(spaceId), (previous) => ({
        tasks: (previous?.tasks ?? []).filter((item) => item.id !== id),
      }));
      setClosed((previous) =>
        Object.fromEntries(
          Object.entries(previous).map(([key, page]) => [
            key,
            { ...page, tasks: page.tasks.filter((item) => item.id !== id) },
          ]),
        ),
      );
    } else if (event.type.startsWith("project.")) {
      void projects.reload({ force: true });
      void setups.reload({ force: true });
      if (event.type === "project.removed") void open.reload({ force: true });
    } else if (event.type.startsWith("task_label.")) {
      void labels.reload({ force: true });
    }
  });

  const loadClosed = useCallback(
    async (projectId: string, more = false) => {
      const before = more ? closed[projectId]?.next : undefined;
      if (more && !before) return;
      const page = await tasksAPI.closedTasks(spaceId, projectId, before);
      setClosed((previous) => ({
        ...previous,
        [projectId]: {
          tasks: more ? [...(previous[projectId]?.tasks ?? []), ...page.tasks] : page.tasks,
          next: page.next,
        },
      }));
    },
    [closed, spaceId],
  );

  const loadArchived = useCallback(
    async (projectId: string) => {
      const page = await tasksAPI.archivedTasks(spaceId, projectId);
      setArchived((previous) => ({ ...previous, [projectId]: page.tasks }));
    },
    [spaceId],
  );

  const patchLocal = useCallback(
    (taskId: string, change: Partial<SpaceTask>) => {
      setSpaceResource<OpenTasks>(openKey(spaceId), (previous) => {
        const list = previous?.tasks ?? [];
        const found = list.find((item) => item.id === taskId);
        return { tasks: found ? placeTask(list, { ...found, ...change }) : list };
      });
    },
    [spaceId],
  );

  const update = useCallback(
    async (task: SpaceTask, change: TaskChange) => {
      const optimistic: Partial<SpaceTask> = {};
      if (change.status) optimistic.status = change.status;
      if (change.priority) optimistic.priority = change.priority;
      if (change.title) optimistic.title = change.title;
      if (change.label_ids) optimistic.label_ids = change.label_ids;
      if (change.due_on !== undefined) optimistic.due_on = change.due_on || undefined;
      if (change.start_on !== undefined) optimistic.start_on = change.start_on || undefined;
      if (change.assignee_user_id !== undefined)
        optimistic.assignee_user_id = change.assignee_user_id;
      if (change.assignee_agent_id !== undefined)
        optimistic.assignee_agent_id = change.assignee_agent_id;
      if (Object.keys(optimistic).length) patchLocal(task.id, optimistic);
      try {
        const saved = await tasksAPI.updateTask(spaceId, task.id, change);
        setSpaceResource<OpenTasks>(openKey(spaceId), (previous) => ({
          tasks: placeTask(previous?.tasks ?? [], saved),
        }));
        setClosed((previous) => placeClosed(previous, saved));
        setArchived((previous) => placeArchived(previous, saved));
        return saved;
      } catch (error) {
        void open.reload({ force: true });
        throw error;
      }
    },
    [open, patchLocal, spaceId],
  );

  return {
    projects: projects.data ?? noProjects,
    projectsReady: projects.data !== undefined,
    projectsError: projects.error,
    tasks: open.data?.tasks ?? noTasks,
    tasksReady: open.data !== undefined,
    tasksError: open.error,
    labels: labels.data ?? noLabels,
    setups: setups.data ?? noSetups,
    reloadSetups: () => setups.reload({ force: true }),
    closed,
    loadClosed,
    archived,
    loadArchived,
    update,
    retry: () => {
      void projects.reload({ force: true });
      void open.reload({ force: true });
      void labels.reload({ force: true });
    },
    reloadLabels: () => labels.reload({ force: true }),
  };
}

export function useProjectListResource(spaceId: string) {
  const projects = useSpaceResource(spaceId ? projectsKey(spaceId) : null, () =>
    tasksAPI.projects(spaceId).then((result) => result.projects),
  );
  const restore = useProjectRepositoryStore((state) => state.restore);
  useEffect(() => {
    if (projects.data?.length) restore(spaceId, projects.data);
  }, [spaceId, projects.data, restore]);
  return projects;
}

export function useSpaceProjects(spaceId: string): SpaceProject[] {
  const projects = useProjectListResource(spaceId);
  return projects.data ?? noProjects;
}

export async function projectNameIn(spaceId: string, projectId: string): Promise<string> {
  if (!spaceId || !projectId) return "";
  const known = peekSpaceResource<SpaceProject[]>(projectsKey(spaceId));
  const projects =
    known ??
    (await refreshSpaceResource(projectsKey(spaceId), () =>
      tasksAPI.projects(spaceId).then((result) => result.projects),
    ).catch(() => noProjects));
  return (
    projects.find(
      (project) => project.id === projectId && project.space_id === spaceId && !project.archived_at,
    )?.name ?? ""
  );
}
