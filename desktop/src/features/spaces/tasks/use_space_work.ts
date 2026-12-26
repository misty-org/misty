import { useCallback, useEffect, useMemo, useRef } from "react";
import {
  peekSpaceResource,
  refreshSpaceResource,
  setSpaceResource,
  useSpaceResource,
} from "@/features/spaces/api/space_resource";
import type {
  FavoriteKind,
  InboxItem,
  ProjectChange,
  SavedView,
  SavedViewChange,
  SpaceProject,
  TaskFavorite,
} from "@misty/work/tasks/project_types";
import { failed } from "./task_errors";
import { tasksAPI } from "./tasks_api";
import { useTaskEvents } from "./use_tasks";

type Part =
  | "projects"
  | "cycles"
  | "views"
  | "favorites"
  | "inbox"
  | "subscriptions"
  | "resources"
  | "updates";

const keyOf = (part: Part, spaceId: string) => `tasks:${part}:${spaceId}`;

const readers = {
  projects: (id: string) => tasksAPI.projects(id).then(({ projects }) => projects),
  cycles: (id: string) => tasksAPI.cycles(id).then(({ cycles }) => cycles),
  views: (id: string) => tasksAPI.views(id).then(({ views }) => views),
  favorites: (id: string) => tasksAPI.favorites(id).then(({ favorites }) => favorites),
  inbox: (id: string) => tasksAPI.inbox(id).then(({ items }) => items),
  subscriptions: (id: string) => tasksAPI.subscriptions(id).then(({ task_ids }) => task_ids),
  resources: (id: string) => tasksAPI.taskResources(id).then(({ resources }) => resources),
  updates: (id: string) => tasksAPI.projectUpdates(id).then(({ updates }) => updates),
};

const nothing: never[] = [];

/** What is read again after each kind of event, by the word before its dot. */
const readAgain: Record<string, readonly Part[]> = {
  task: ["projects", "cycles"],
  team: ["projects", "cycles", "views"],
  team_cycle: ["cycles"],
  project: ["projects", "updates"],
  task_view: ["views"],
  task_resource: ["resources"],
  task_inbox: ["inbox"],
  task_favorites: ["favorites"],
  task_subscription: ["subscriptions"],
};

function usePart<P extends Part>(part: P, spaceId: string) {
  type Items = Awaited<ReturnType<(typeof readers)[P]>>;
  const kept = useSpaceResource<Items>(
    spaceId ? keyOf(part, spaceId) : null,
    () => readers[part](spaceId) as Promise<Items>,
  );
  return { items: kept.data ?? (nothing as Items), ready: kept.data !== undefined, ...kept };
}

const sameFavorite = (a: TaskFavorite, b: TaskFavorite) =>
  a.kind === b.kind && a.target_id === b.target_id;

/** A Space's projects, cycles, saved views and pinned links, and the person's own inbox there. */
export function useSpaceWork(spaceId: string) {
  const projects = usePart("projects", spaceId);
  const cycles = usePart("cycles", spaceId);
  const views = usePart("views", spaceId);
  const favorites = usePart("favorites", spaceId);
  const inbox = usePart("inbox", spaceId);
  const subscriptions = usePart("subscriptions", spaceId);
  const resources = usePart("resources", spaceId);
  const updates = usePart("updates", spaceId);

  // Several events come at once when one thing is moved, and each list is read once for them.
  const waiting = useRef<{ parts: Set<Part>; timer: number }>({ parts: new Set(), timer: 0 });
  const again = useCallback(
    (parts: readonly Part[]) => {
      const { current } = waiting;
      for (const part of parts) current.parts.add(part);
      window.clearTimeout(current.timer);
      current.timer = window.setTimeout(() => {
        const due = [...current.parts];
        current.parts.clear();
        for (const part of due)
          void refreshSpaceResource<unknown>(keyOf(part, spaceId), () =>
            readers[part](spaceId),
          ).catch(() => undefined);
      }, 250);
    },
    [spaceId],
  );
  useEffect(() => {
    const { current } = waiting;
    return () => window.clearTimeout(current.timer);
  }, [spaceId]);
  const spaceIds = useMemo(() => [spaceId], [spaceId]);
  useTaskEvents(spaceIds, (event) => again(readAgain[event.type.split(".")[0]!] ?? []));

  const placeProject = useCallback(
    (project: SpaceProject) =>
      setSpaceResource<SpaceProject[]>(keyOf("projects", spaceId), (known = []) =>
        known.some((item) => item.id === project.id)
          ? known.map((item) =>
              item.id === project.id && item.revision <= project.revision ? project : item,
            )
          : [...known, project],
      ),
    [spaceId],
  );
  const placeView = useCallback(
    (view: SavedView) =>
      setSpaceResource<SavedView[]>(keyOf("views", spaceId), (known = []) =>
        known.some((item) => item.id === view.id)
          ? known.map((item) => (item.id === view.id ? view : item))
          : [...known, view],
      ),
    [spaceId],
  );

  const changeProject = useCallback(
    async (project: SpaceProject, change: ProjectChange) => {
      const { milestones, description: _description, archived: _archived, ...shown } = change;
      placeProject({
        ...project,
        ...shown,
        ...(milestones?.every((item) => item.id)
          ? { milestones: milestones as SpaceProject["milestones"] }
          : {}),
      });
      try {
        const saved = await tasksAPI.updateProject(spaceId, project.id, change);
        placeProject(saved);
        return saved;
      } catch (error) {
        setSpaceResource<SpaceProject[]>(keyOf("projects", spaceId), (known = []) =>
          known.map((item) => (item.id === project.id ? project : item)),
        );
        failed("That change didn't save.")(error);
        throw error;
      }
    },
    [placeProject, spaceId],
  );
  const changeView = useCallback(
    async (view: SavedView, change: SavedViewChange) => {
      placeView({ ...view, ...change });
      try {
        const saved = await tasksAPI.updateView(spaceId, view.id, change);
        placeView(saved);
        return saved;
      } catch (error) {
        placeView(view);
        failed("The view couldn't be changed.")(error);
        throw error;
      }
    },
    [placeView, spaceId],
  );

  const setFavorites = useCallback(
    (next: readonly TaskFavorite[]) => {
      const key = keyOf("favorites", spaceId);
      const before = peekSpaceResource<TaskFavorite[]>(key) ?? [];
      setSpaceResource<TaskFavorite[]>(key, [...next]);
      void tasksAPI.setFavorites(spaceId, next).catch((error: unknown) => {
        setSpaceResource<TaskFavorite[]>(key, before);
        failed("Favorites couldn't be changed.")(error);
      });
    },
    [spaceId],
  );
  const isFavorite = (kind: FavoriteKind, id: string) =>
    favorites.items.some((item) => sameFavorite(item, { kind, target_id: id }));
  const toggleFavorite = (kind: FavoriteKind, id: string) => {
    const one = { kind, target_id: id };
    setFavorites(
      isFavorite(kind, id)
        ? favorites.items.filter((item) => !sameFavorite(item, one))
        : [...favorites.items, one],
    );
  };

  /** Shows the inbox as it will be, and reads it again when the server refuses. */
  const changeInbox = useCallback(
    async (next: (items: InboxItem[]) => InboxItem[], save: () => Promise<unknown>) => {
      const key = keyOf("inbox", spaceId);
      setSpaceResource<InboxItem[]>(key, (known = []) => next(known));
      try {
        await save();
      } catch (error) {
        failed("The inbox couldn't be changed.")(error);
        again(["inbox"]);
      }
    },
    [again, spaceId],
  );
  const updateInbox = useCallback(
    (item: InboxItem, change: { read?: boolean; snoozed_until?: string | null }) =>
      changeInbox(
        (items) =>
          items.map((other) =>
            other.id !== item.id
              ? other
              : {
                  ...other,
                  ...(change.read === undefined
                    ? {}
                    : { read_at: change.read ? new Date().toISOString() : undefined }),
                  ...(change.snoozed_until === undefined
                    ? {}
                    : { snoozed_until: change.snoozed_until ?? undefined }),
                },
          ),
        () => tasksAPI.updateInboxItem(spaceId, item.id, change),
      ),
    [changeInbox, spaceId],
  );

  const follow = async (taskId: string, subscribed: boolean) => {
    const key = keyOf("subscriptions", spaceId);
    const change = (on: boolean) =>
      setSpaceResource<string[]>(key, (known = []) => [
        ...known.filter((id) => id !== taskId),
        ...(on ? [taskId] : []),
      ]);
    change(subscribed);
    try {
      await tasksAPI.subscribe(spaceId, taskId, subscribed);
    } catch (error) {
      change(!subscribed);
      failed("That couldn't be changed.")(error);
    }
  };

  return {
    spaceId,
    projects: useMemo(
      () => projects.items.filter((project) => !project.archived_at),
      [projects.items],
    ),
    projectsReady: projects.ready,
    projectsError: projects.error,
    cycles: cycles.items,
    cyclesReady: cycles.ready,
    views: views.items,
    viewsReady: views.ready,
    favorites: favorites.items,
    inbox: inbox.items,
    inboxReady: inbox.ready,
    inboxError: inbox.error,
    subscriptions: subscriptions.items,
    resources: resources.items,
    updates: updates.items,
    placeProject,
    changeProject,
    placeView,
    changeView,
    setFavorites,
    isFavorite,
    toggleFavorite,
    updateInbox,
    changeInbox,
    follow,
    reload: again,
  };
}

export type SpaceWork = ReturnType<typeof useSpaceWork>;
