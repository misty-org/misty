import { createUiMemory } from "@misty/ui";

/** The person's own places. */
export type OwnPlace = "inbox" | "mine" | "reviews" | "calendar";
/** The places of a whole Space. */
export type SpacePlace = "home" | "projects" | "views" | "all" | "teams" | "labels";
/** The places inside a team. */
export type TeamPlace =
  | "team_home"
  | "triage"
  | "team"
  | "cycles"
  | "team_projects"
  | "team_views"
  | "repository"
  | "settings";
/** Pages about one thing. */
export type ThingPlace = "cycle" | "project" | "view";

/** Where the page is. */
export type TaskScope =
  { kind: OwnPlace | SpacePlace } | { kind: TeamPlace | ThingPlace; id: string };

/** Where G and then a key goes, whatever the page shows. */
export const placeKeys: Record<string, OwnPlace | SpacePlace> = {
  i: "inbox",
  m: "mine",
  r: "reviews",
  d: "calendar",
  h: "home",
  p: "projects",
  v: "views",
  u: "views",
  l: "labels",
};
/** The keys that go to a place, as they read beside it. */
export function placeShortcut(place: OwnPlace | SpacePlace): string | undefined {
  const key = Object.keys(placeKeys).find((item) => placeKeys[item] === place);
  return key && `G then ${key.toUpperCase()}`;
}

const teamPlaces: readonly string[] = [
  "team_home",
  "triage",
  "team",
  "cycles",
  "team_projects",
  "team_views",
  "repository",
  "settings",
];
const plainPlaces: readonly string[] = [
  "inbox",
  "mine",
  "reviews",
  "calendar",
  "home",
  "projects",
  "views",
  "all",
  "teams",
  "labels",
];

export const inTeam = (scope: TaskScope): scope is { kind: TeamPlace; id: string } =>
  teamPlaces.includes(scope.kind);

export const scopeId = (scope: TaskScope) => ("id" in scope ? scope.id : undefined);

export const sameScope = (a: TaskScope, b: TaskScope) =>
  a.kind === b.kind && scopeId(a) === scopeId(b);

/** The places that list tasks. A project lists them in one of its tabs. */
const listPlaces: readonly string[] = [
  "mine",
  "calendar",
  "all",
  "team",
  "triage",
  "cycle",
  "project",
  "view",
];
export const listsTasks = (scope: TaskScope) => listPlaces.includes(scope.kind);

function readScope(stored: unknown): TaskScope | undefined {
  if (!stored || typeof stored !== "object") return undefined;
  const { kind, id } = stored as { kind?: unknown; id?: unknown };
  if (typeof kind !== "string") return undefined;
  if (plainPlaces.includes(kind)) return { kind } as TaskScope;
  if (typeof id !== "string" || !id || kind === "settings") return undefined;
  return teamPlaces.includes(kind) || kind === "cycle" || kind === "project" || kind === "view"
    ? ({ kind, id } as TaskScope)
    : undefined;
}

/** The place last open in each Space. */
const lastPlaces = createUiMemory<TaskScope>({ scope: "tasks-place", normalize: readScope });

/** The team the last task was made in, by Space. */
export const lastMadeIn = createUiMemory<string>({
  scope: "teams-made-in",
  normalize: (stored) => (typeof stored === "string" ? stored : undefined),
});

export const firstScope = (spaceId: string): TaskScope =>
  lastPlaces.get(spaceId) ?? { kind: "mine" };

export function rememberScope(spaceId: string, scope: TaskScope) {
  if (scope.kind !== "settings") lastPlaces.set(spaceId, () => scope);
}
