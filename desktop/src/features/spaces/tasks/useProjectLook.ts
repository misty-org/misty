import { createUiMemory } from "@misty-ui/desktop";
import {
  defaultProjectLook,
  readProjectLook,
  type ProjectLook,
  type ProjectSubject,
} from "@misty/core/tasks/projectLists";
import type { SavedView } from "@misty/core/tasks/projectTypes";
import type { SpaceWork } from "./useSpaceWork";

/** How each list of projects looks on this device, over what it starts with. */
const kept = createUiMemory<Partial<ProjectLook>>({
  scope: "tasks-projects-look",
  normalize: (stored) => {
    const look = readProjectLook(stored);
    return Object.keys(look).length ? look : undefined;
  },
});

export function useProjectLook(key: string, work: SpaceWork, saved?: SavedView) {
  const own = kept.useEntry(key);
  const look: ProjectLook = {
    ...defaultProjectLook,
    ...(saved ? readProjectLook(saved.config) : {}),
    ...own,
  };
  const publish = async () => {
    if (!saved) return;
    await work.changeView(saved, { config: { ...look } });
    kept.set(key, undefined);
  };
  const change = (next: Partial<ProjectLook>) => {
    // A view of one's own keeps every change. One that others use waits to be told.
    if (saved && !saved.shared && saved.can_manage)
      void work.changeView(saved, { config: { ...look, ...next } }).catch(() => undefined);
    else kept.set(key, (now) => ({ ...now, ...next }));
  };
  return {
    look,
    change,
    /** Leaves only what has one of these, or everything where there are none. */
    narrow: (subject: ProjectSubject, values: string[]) => {
      const { [subject]: _gone, ...rest } = look.only;
      change({ only: values.length ? { ...rest, [subject]: values } : rest });
    },
    reset: () => kept.set(key, undefined),
    publish,
    /** Whether the open view was changed here and others still see it as it was. */
    unpublished: Boolean(saved?.shared && own),
  };
}

export type ProjectLookState = ReturnType<typeof useProjectLook>;
