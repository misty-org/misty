import { createUiMemory } from "@misty-ui/desktop";
import type { SpacePlace } from "./taskScope";

const yes = (stored: unknown) => (stored === true ? true : undefined);

const folded = createUiMemory<boolean>({
  scope: "tasks-sidebar-folded",
  limit: 1,
  normalize: yes,
});

/** Whether the Tasks page's sidebar is folded away, kept for the device. */
export const tasksSidebar = {
  useFolded: () => folded.useEntry("folded") ?? false,
  toggle: () => folded.set("folded", (current) => (current ? undefined : true)),
};

/** The sections and the teams folded away in the sidebar. */
const foldedParts = createUiMemory<boolean>({ scope: "tasks-sidebar-parts", normalize: yes });
export const sidebarParts = {
  useOpen: (part: string) => !(foldedParts.useEntry(part) ?? false),
  toggle: (part: string) => foldedParts.set(part, (current) => (current ? undefined : true)),
  open: (part: string) => foldedParts.set(part, undefined),
};

export const optionalPlaces: readonly SpacePlace[] = [
  "home",
  "projects",
  "views",
  "all",
  "teams",
  "labels",
];
const shownAtFirst: SpacePlace[] = ["home", "projects", "views"];

const places = createUiMemory<SpacePlace[]>({
  scope: "tasks-sidebar-places",
  normalize: (stored) =>
    Array.isArray(stored) ? optionalPlaces.filter((place) => stored.includes(place)) : undefined,
});

/** Which of a Space's places stand in the sidebar. The rest are under More. */
export const sidebarPlaces = {
  useShown: (spaceId: string) => places.useEntry(spaceId) ?? shownAtFirst,
  show: (spaceId: string, place: SpacePlace, on: boolean) =>
    places.set(spaceId, (current = shownAtFirst) =>
      on ? [...current, place] : current.filter((item) => item !== place),
    ),
};
