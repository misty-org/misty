import type { MemoryPlace, MemoryPlaceKind } from "../memory/memory_types";

/** What an agent may do without its owner. Later in the list is stricter. */
export const choices = ["yes", "ask", "no"] as const;
export type Choice = (typeof choices)[number];

export type SpacePage = "social" | "tasks" | "library" | "work";
export type OwnPage = "my_work" | "bots" | "calendar" | "memory" | "hub" | "settings";
export type RulePage = SpacePage | OwnPage;

export const spacePages: readonly SpacePage[] = ["social", "tasks", "library", "work"];
export const ownPages: readonly OwnPage[] = [
  "my_work",
  "bots",
  "calendar",
  "memory",
  "hub",
  "settings",
];

/** The parts of a rule one channel, team, page or shared workspace can make stricter. */
export interface PlaceRules {
  read?: Choice;
  change?: Choice;
  share_outside?: Choice;
}

export interface PageRules {
  read: Choice;
  change: Record<string, Choice>;
  share_outside: Choice;
  /** 0 is no limit. */
  changes_per_hour: number;
  notes: string;
  places: Record<string, PlaceRules>;
}

/** One channel, team, page or shared workspace that can be stricter than its page. */
export interface DocumentPlace extends Omit<MemoryPlace, "kind"> {
  kind: MemoryPlaceKind | "workspace";
}

/** What agents may do on one page, as people and agents both read it. */
export interface PermissionDocument {
  page: RulePage;
  /** Empty for the owner's own document. */
  space_id: string;
  version: string;
  revision: number;
  can_edit: boolean;
  rules: PageRules;
  updated_by: string;
  updated_at: string;
  shared: string;
  own: string;
  never: string;
  places: DocumentPlace[];
  text: string;
  signature?: string;
  signed_by_device_id?: string;
}

interface PageWords {
  name: string;
  /** What reading means here. */
  read: string;
  groups: Record<string, { label: string; line: string }>;
}

export const pageWords: Record<RulePage, PageWords> = {
  social: {
    name: "Social",
    read: "Read the channels the person can open.",
    groups: { organize: { label: "Organize channels", line: "Make, rename and pin." } },
  },
  tasks: {
    name: "Tasks",
    read: "Read tasks and projects.",
    groups: {
      create: { label: "Create", line: "New tasks and projects." },
      edit: { label: "Change", line: "Status, people, dates and text." },
      organize: { label: "Organize", line: "Teams, labels and how a team works." },
    },
  },
  library: {
    name: "Library",
    read: "Read notebooks and pages.",
    groups: {
      create: { label: "Create", line: "New pages, sheets, slides and files." },
      edit: { label: "Change", line: "What a page or file says." },
      organize: { label: "Organize", line: "Move, rename and go back to an earlier version." },
    },
  },
  work: {
    name: "Shared workspaces",
    read: "Read what is said and built in shared workspaces.",
    groups: {
      run: { label: "Start work", line: "Run an agent here." },
      edit: { label: "Change files", line: "In the shared copy." },
      push: { label: "Push", line: "To the shared branch." },
    },
  },
  my_work: {
    name: "Build",
    read: "Read your chats, projects and files.",
    groups: {
      start_agents: { label: "Start agents", line: "Each in its own chat." },
      edit_files: { label: "Change files", line: "In projects it may open." },
      commands: { label: "Run commands", line: "In projects it may open." },
      worktrees: { label: "Make worktrees", line: "Separate copies of a project." },
      push: { label: "Push", line: "Branches and draft pull requests." },
    },
  },
  bots: {
    name: "Bots",
    read: "See your Bots and what they did.",
    groups: {
      ask_bots: { label: "Ask Bots", line: "Give one of your Bots work." },
      schedules: { label: "Set schedules", line: "Work that repeats." },
      notes: { label: "Write notes", line: "A Bot's own pages." },
    },
  },
  calendar: {
    name: "Calendar",
    read: "See your calendar.",
    groups: { plan: { label: "Plan time", line: "Add, move and remove." } },
  },
  memory: {
    name: "Memory",
    read: "Recall what is remembered.",
    groups: { forget: { label: "Forget", line: "Put something in the trash." } },
  },
  hub: {
    name: "Hub",
    read: "See your devices and extensions.",
    groups: { extensions: { label: "Change extensions", line: "Skills and tool servers." } },
  },
  settings: {
    name: "Settings",
    read: "See how Misty looks and behaves.",
    groups: { appearance: { label: "Change settings", line: "Appearance and layout." } },
  },
};

const everyGroup = (page: RulePage, choice: Choice): Record<string, Choice> =>
  Object.fromEntries(Object.keys(pageWords[page].groups).map((group) => [group, choice]));

const asking = (page: SpacePage): PageRules => ({
  read: "yes",
  change: everyGroup(page, "ask"),
  share_outside: "ask",
  changes_per_hour: 60,
  notes: "",
  places: {},
});

const own = (page: OwnPage, change: Choice, share: Choice): PageRules => ({
  read: "yes",
  change: everyGroup(page, change),
  share_outside: share,
  changes_per_hour: 0,
  notes: "",
  places: {},
});

/** What a page says until someone changes it. The server and the tool server start from the same list. */
export const defaultRules: Record<RulePage, PageRules> = {
  social: asking("social"),
  tasks: asking("tasks"),
  library: asking("library"),
  work: asking("work"),
  my_work: {
    ...own("my_work", "yes", "yes"),
    change: { ...everyGroup("my_work", "yes"), push: "ask" },
  },
  bots: own("bots", "yes", "yes"),
  calendar: own("calendar", "yes", "ask"),
  memory: own("memory", "yes", "ask"),
  hub: own("hub", "ask", "yes"),
  settings: own("settings", "ask", "yes"),
};

/** The owner's own rules for a Space page only make a Space's stricter, so they start out open. */
export const openRules = (page: RulePage): PageRules => ({
  read: "yes",
  change: everyGroup(page, "yes"),
  share_outside: "yes",
  changes_per_hour: 0,
  notes: "",
  places: {},
});

export const isSpacePage = (page: string): page is SpacePage =>
  (spacePages as readonly string[]).includes(page);

const rank = (choice: Choice) => choices.indexOf(choice);
export const stricter = (...all: (Choice | undefined)[]): Choice =>
  all.reduce<Choice>((most, one) => (one && rank(one) > rank(most) ? one : most), "yes");

const choiceOf = (value: unknown, otherwise: Choice): Choice =>
  choices.find((choice) => choice === value) ?? otherwise;

/** Rules with every field, whatever an older server or document left out. */
export function rulesOf(page: RulePage, value: unknown, start = defaultRules[page]): PageRules {
  const raw = (value ?? {}) as Partial<PageRules>;
  return {
    read: choiceOf(raw.read, start.read),
    change: Object.fromEntries(
      Object.entries(start.change).map(([group, choice]) => [
        group,
        choiceOf(raw.change?.[group], choice),
      ]),
    ),
    share_outside: choiceOf(raw.share_outside, start.share_outside),
    changes_per_hour:
      typeof raw.changes_per_hour === "number" ? raw.changes_per_hour : start.changes_per_hour,
    notes: typeof raw.notes === "string" ? raw.notes : "",
    places: raw.places ?? {},
  };
}

export const placeKey = (kind: string, id: string) => `${kind}:${id}`;

/** Rules with one place changed. A place that says nothing more than its page is left out. */
export function withPlace(rules: PageRules, key: string, change: PlaceRules): PageRules {
  const next = { ...rules.places[key], ...change };
  const said = Object.fromEntries(
    Object.entries(next).filter(([, choice]) => choice && choice !== "yes"),
  ) as PlaceRules;
  const { [key]: _, ...others } = rules.places;
  return { ...rules, places: Object.keys(said).length ? { ...others, [key]: said } : others };
}

/** Whether a change lets agents do more than before, which the owner proves with their fingerprint. */
export function givesMore(before: PageRules, after: PageRules): boolean {
  const looser = (from: Choice | undefined, to: Choice | undefined) =>
    rank(to ?? "yes") < rank(from ?? "yes");
  if (looser(before.read, after.read) || looser(before.share_outside, after.share_outside)) {
    return true;
  }
  if (
    Object.keys(before.change).some((group) => looser(before.change[group], after.change[group]))
  ) {
    return true;
  }
  const limit = (perHour: number) => perHour || Infinity;
  if (limit(after.changes_per_hour) > limit(before.changes_per_hour)) return true;
  return Object.entries(before.places).some(([key, place]) => {
    const next = after.places[key];
    return (
      looser(place.read, next?.read) ||
      looser(place.change, next?.change) ||
      looser(place.share_outside, next?.share_outside)
    );
  });
}

export const choiceWords: Record<Choice, string> = { yes: "Yes", ask: "Ask first", no: "No" };
export const shareWords: Record<Choice, string> = { yes: "Yes", ask: "Ask", no: "No" };

export const hourLimits = [10, 30, 60, 120, 0] as const;
export const hourLimitWords = (limit: number) => (limit ? `${limit} an hour` : "No limit");

/** The most a document's notes can hold. */
export const longestNotes = 4000;
