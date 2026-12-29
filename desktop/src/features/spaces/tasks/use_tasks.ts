import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { SpaceEvent } from "@/features/spaces/api/dto/core";
import {
  peekSpaceResource,
  refreshSpaceResource,
  setSpaceResource,
  useSpaceResource,
  useSpaceResources,
} from "@/features/spaces/api/space_resource";
import { spaceTaskEvent } from "@/features/spaces/list/apply_realtime_event";
import { useProjectRepositoryStore } from "./project_repository_store";
import { tasksAPI } from "./tasks_api";
import {
  placeArchived,
  placeClosed,
  placeTask,
  shownChange,
  spacePage,
  type ClosedPages,
} from "@misty/work/tasks/task_lists";
import type { SpaceTeam, SpaceTask, TaskChange, TaskWithin } from "@misty/work/tasks/task_types";

const teamsKey = (spaceId: string) => `tasks:teams:${spaceId}`;
const openKey = (spaceId: string) => `tasks:open:${spaceId}`;
const labelsKey = (spaceId: string) => `tasks:labels:${spaceId}`;
const setupsKey = (spaceId: string) => `tasks:setups:${spaceId}`;

type OpenTasks = { tasks: SpaceTask[] };
const openList = ({ tasks }: OpenTasks) => tasks;

const noTeams: SpaceTeam[] = [];

const readTeams = (spaceId: string) => tasksAPI.teams(spaceId).then((result) => result.teams);
const readSetups = (spaceId: string) => tasksAPI.setups(spaceId).then((result) => result.setups);
const readLabels = (spaceId: string) => tasksAPI.labels(spaceId).then((result) => result.labels);

/** What happens to the tasks of a Space, or of several. */
export function useTaskEvents(spaceIds: readonly string[], onEvent: (event: SpaceEvent) => void) {
  const latest = useRef({ spaceIds, onEvent });
  useEffect(() => {
    latest.current = { spaceIds, onEvent };
  });
  useEffect(() => {
    const listen = (raw: Event) => {
      const event = (raw as CustomEvent<SpaceEvent>).detail;
      if (event?.space_id && latest.current.spaceIds.includes(event.space_id))
        latest.current.onEvent(event);
    };
    window.addEventListener(spaceTaskEvent, listen);
    return () => window.removeEventListener(spaceTaskEvent, listen);
  }, []);
}

export async function saveProjectRepository(
  spaceId: string,
  teamId: string,
  url: string,
  branch: string,
  revision?: number,
) {
  const saved = await tasksAPI.updateTeam(spaceId, teamId, {
    repository_url: url,
    repository_default_branch: branch,
    ...(revision !== undefined ? { revision } : {}),
  });
  const key = teamsKey(spaceId);
  const teams = peekSpaceResource<SpaceTeam[]>(key);
  if (teams) {
    setSpaceResource(
      key,
      teams.map((item) => (item.id === teamId && item.revision <= saved.revision ? saved : item)),
    );
  }
}

/** One list of finished or archived tasks: a team's, a project's, a cycle's or a whole Space's. */
export interface TaskSource {
  spaceId: string;
  within?: TaskWithin;
}

const sourceKey = ({ spaceId, within }: TaskSource) =>
  within?.cycle ?? within?.project ?? within?.team ?? spacePage(spaceId);

/** Reads the same thing for one Space or for all of them, and keeps it as it changes. */
function useForSpaces<Value, Item>(
  spaceIds: readonly string[],
  key: (spaceId: string) => string,
  read: (spaceId: string) => Promise<Value>,
  itemsOf: (value: Value) => Item[],
) {
  const { entries, reload } = useSpaceResources(spaceIds.map(key), (at) => read(spaceIds[at]!));
  const known = entries.some((entry) => entry.data !== undefined);
  const latest = useRef(itemsOf);
  return {
    data: useMemo(
      () => entries.flatMap(({ data }) => (data === undefined ? [] : latest.current(data))),
      [entries],
    ),
    reload,
    /** Set once every Space answered, or some did and the others failed. */
    ready: entries.every((entry) => entry.data !== undefined || (known && Boolean(entry.error))),
    error: entries.find((entry) => entry.error)?.error,
  };
}

const itself = <Item>(items: Item[]) => items;

/** The teams and tasks of the Spaces a page looks into. */
export function useTasksData(spaceIds: readonly string[]) {
  const teams = useForSpaces(spaceIds, teamsKey, readTeams, itself);
  const labels = useForSpaces(spaceIds, labelsKey, readLabels, itself);
  const setups = useForSpaces(spaceIds, setupsKey, readSetups, itself);
  const open = useForSpaces(spaceIds, openKey, tasksAPI.openTasks, openList);
  const [closed, setClosed] = useState<ClosedPages>({});
  const [archived, setArchived] = useState<Record<string, SpaceTask[]>>({});
  const restore = useProjectRepositoryStore((state) => state.restore);
  useEffect(() => {
    for (const spaceId of new Set(teams.data.map((team) => team.space_id)))
      restore(spaceId, teams.data);
  }, [teams.data, restore]);

  const place = useCallback((task: SpaceTask) => {
    setSpaceResource<OpenTasks>(openKey(task.space_id), (previous) => ({
      tasks: placeTask(previous?.tasks ?? [], task),
    }));
    setClosed((previous) => placeClosed(previous, task));
    setArchived((previous) => placeArchived(previous, task));
  }, []);

  useTaskEvents(spaceIds, (event) => {
    const spaceId = event.space_id;
    const task = event.payload.task as SpaceTask | undefined;
    if (event.type === "task.created" || event.type === "task.updated") {
      if (!task) return;
      place(task);
      void refreshSpaceResource(teamsKey(spaceId), () => readTeams(spaceId));
    } else if (event.type === "task.reordered") {
      // A full list was spread out, so what is kept here has old places.
      open.reload();
    } else if (event.type === "task.removed") {
      const id = String(event.payload.task_id ?? event.entity_id ?? "");
      const others = (tasks: SpaceTask[]) => tasks.filter((item) => item.id !== id);
      setSpaceResource<OpenTasks>(openKey(spaceId), (previous) => ({
        tasks: others(previous?.tasks ?? []),
      }));
      setClosed((previous) =>
        Object.fromEntries(
          Object.entries(previous).map(([key, page]) => [
            key,
            { ...page, tasks: others(page.tasks) },
          ]),
        ),
      );
      setArchived((previous) =>
        Object.fromEntries(Object.entries(previous).map(([key, tasks]) => [key, others(tasks)])),
      );
    } else if (event.type.startsWith("team.")) {
      teams.reload();
      setups.reload();
      if (event.type === "team.removed") open.reload();
    } else if (event.type.startsWith("task_label.")) {
      labels.reload();
    }
  });

  /** Reads the finished tasks of some lists, or the ones before those already read. */
  const loadClosed = useCallback(
    async (sources: readonly TaskSource[], more = false) => {
      await Promise.all(
        sources.map(async (source) => {
          const key = sourceKey(source);
          const before = more ? closed[key]?.next : undefined;
          if (more && !before) return;
          const page = await tasksAPI.closedTasks(source.spaceId, source.within, before);
          setClosed((previous) => ({
            ...previous,
            [key]: {
              tasks: more ? [...(previous[key]?.tasks ?? []), ...page.tasks] : page.tasks,
              next: page.next,
            },
          }));
        }),
      );
    },
    [closed],
  );

  const loadArchived = useCallback(async (sources: readonly TaskSource[]) => {
    await Promise.all(
      sources.map(async (source) => {
        const page = await tasksAPI.archivedTasks(source.spaceId, source.within);
        setArchived((previous) => ({ ...previous, [sourceKey(source)]: page.tasks }));
      }),
    );
  }, []);

  const latest = useRef({ tasks: open.data, setups: setups.data, reload: open.reload });
  useEffect(() => {
    latest.current = { tasks: open.data, setups: setups.data, reload: open.reload };
  });
  /** Shows a change at once, and takes it back when the server refuses it. */
  const update = useCallback(
    async (task: SpaceTask, change: TaskChange) => {
      const known = latest.current;
      place({
        ...task,
        ...shownChange(change, {
          setup: known.setups.find((setup) => setup.team_id === task.team_id),
          after: known.tasks.find((item) => item.id === change.after),
        }),
      });
      try {
        const saved = await tasksAPI.updateTask(task.space_id, task.id, change);
        place(saved);
        return saved;
      } catch (error) {
        place(task);
        known.reload();
        throw error;
      }
    },
    [place],
  );

  const pages = (sources: readonly TaskSource[]) =>
    sources.map((source) => closed[sourceKey(source)]);
  return {
    teams: teams.data,
    teamsReady: teams.ready,
    teamsError: teams.error,
    tasks: open.data,
    tasksReady: open.ready,
    tasksError: open.error,
    labels: labels.data,
    setups: setups.data,
    /** The finished tasks read so far, or nothing until all the lists were. */
    closedIn: (sources: readonly TaskSource[]) => {
      const read = pages(sources);
      return read.every(Boolean)
        ? { tasks: read.flatMap((page) => page!.tasks), more: read.some((page) => page!.next) }
        : undefined;
    },
    archivedIn: (sources: readonly TaskSource[]) => {
      const read = sources.map((source) => archived[sourceKey(source)]);
      return read.every(Boolean) ? read.flatMap((page) => page!) : undefined;
    },
    closed,
    loadClosed,
    archived,
    loadArchived,
    place,
    update,
    retry: () => {
      teams.reload();
      open.reload();
      labels.reload();
      setups.reload();
    },
    reloadTeams: teams.reload,
    /** Shows the teams in another order before the server has them in it. */
    orderTeams: (ids: readonly string[]) => {
      const [spaceId] = spaceIds;
      if (spaceId)
        setSpaceResource<SpaceTeam[]>(teamsKey(spaceId), (known = []) =>
          [...known].sort((a, b) => ids.indexOf(a.id) - ids.indexOf(b.id)),
        );
    },
    reloadLabels: labels.reload,
    reloadSetups: setups.reload,
  };
}

export type TasksData = ReturnType<typeof useTasksData>;

/** A Space's teams, read once. */
export const loadSpaceTeams = (spaceId: string) => readTeams(spaceId);

export function useTeamListResource(spaceId: string) {
  const teams = useSpaceResource(spaceId ? teamsKey(spaceId) : null, () => readTeams(spaceId));
  const restore = useProjectRepositoryStore((state) => state.restore);
  useEffect(() => {
    if (teams.data?.length) restore(spaceId, teams.data);
  }, [spaceId, teams.data, restore]);
  return teams;
}

export function useSpaceTeams(spaceId: string): SpaceTeam[] {
  const teams = useTeamListResource(spaceId);
  return teams.data ?? noTeams;
}
