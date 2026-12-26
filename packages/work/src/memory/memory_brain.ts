import type {
  MemoryEvent,
  MemoryFact,
  MemoryGraphData,
  MemoryGraphFact,
  MemoryHowTo,
  MemoryNow,
  MemoryRefresh,
  MemorySource,
  MemorySubject,
} from "./memory_types";

/** One dot and one line of the brain, as `MemoryGraph` in Misty's UI library takes them. */
export interface BrainNode {
  id: string;
  part: "now" | "past" | "facts" | "how_tos";
  label: string;
  subject?: boolean;
  own?: boolean;
  at: number;
  until?: number;
}

export interface BrainLink {
  from: string;
  to: string;
  kind: "about" | "source" | "time" | "use";
}

export interface Brain {
  nodes: BrainNode[];
  links: BrainLink[];
}

export const subjectId = (key: string) => `about:${key}`;
export const nowId = (sessionId: string) => `now:${sessionId}`;

/** The brain of a Space as dots and lines. Every dot is a real memory and every line a real link. */
export function brainOf(data: MemoryGraphData): Brain {
  const nodes: BrainNode[] = [];
  const links: BrainLink[] = [];
  const subjects = new Map<string, BrainNode>();
  const events = new Map(data.events.map((event) => [event.source_id, event.id]));
  for (const fact of data.facts) {
    const at = Date.parse(fact.learned_at);
    nodes.push({
      id: fact.id,
      part: "facts",
      label: fact.statement,
      own: !fact.shared,
      at,
      ...(fact.until ? { until: Date.parse(fact.until) } : {}),
    });
    for (const subject of fact.subjects) {
      const id = subjectId(subject.key);
      const known = subjects.get(id);
      if (known) known.at = Math.min(known.at, at);
      else subjects.set(id, { id, part: "facts", label: subject.name, subject: true, at });
      links.push({ from: id, to: fact.id, kind: "about" });
    }
    for (const chat of fact.chats) {
      const event = events.get(chat);
      if (event) links.push({ from: event, to: fact.id, kind: "source" });
    }
  }
  nodes.push(...subjects.values());
  const past = [...data.events].sort(
    (a, b) => Date.parse(a.happened_at) - Date.parse(b.happened_at),
  );
  past.forEach((event, at) => {
    nodes.push({
      id: event.id,
      part: "past",
      label: event.title || event.line,
      own: true,
      at: Date.parse(event.happened_at),
    });
    const before = past[at - 1];
    if (before) links.push({ from: before.id, to: event.id, kind: "time" });
  });
  for (const howTo of data.how_tos) {
    nodes.push({
      id: howTo.id,
      part: "how_tos",
      label: howTo.title,
      own: !howTo.shared,
      at: Date.parse(howTo.created_at),
    });
  }
  const known = new Set(nodes.map((node) => node.id));
  for (const now of data.now) {
    nodes.push({
      id: nowId(now.session_id),
      part: "now",
      label: now.title,
      own: true,
      at: Date.parse(now.since),
    });
    for (const used of now.uses) {
      if (known.has(used)) links.push({ from: nowId(now.session_id), to: used, kind: "use" });
    }
  }
  return { nodes, links };
}

/** When the first memory began, for the start of the time slider. */
export function brainBegan(brain: Brain, now: number): number {
  return brain.nodes.reduce((first, node) => Math.min(first, node.at), now);
}

export const factsAbout = (data: MemoryGraphData, key: string): MemoryGraphFact[] =>
  data.facts.filter((fact) => !fact.until && fact.subjects.some((subject) => subject.key === key));

export const learnedFrom = (data: MemoryGraphData, event: MemoryEvent): MemoryGraphFact[] =>
  data.facts.filter((fact) => !fact.until && fact.chats.includes(event.source_id));

export type FoundMemory =
  | { kind: "fact"; fact: MemoryGraphFact }
  | { kind: "event"; event: MemoryEvent }
  | { kind: "how_to"; howTo: MemoryHowTo }
  | { kind: "now"; now: MemoryNow }
  | { kind: "subject"; subject: MemorySubject };

/** The memory a dot stands for. */
export function findMemory(data: MemoryGraphData, id: string): FoundMemory | null {
  const fact = data.facts.find((item) => item.id === id);
  if (fact) return { kind: "fact", fact };
  const event = data.events.find((item) => item.id === id);
  if (event) return { kind: "event", event };
  const howTo = data.how_tos.find((item) => item.id === id);
  if (howTo) return { kind: "how_to", howTo };
  const now = data.now.find((item) => nowId(item.session_id) === id);
  if (now) return { kind: "now", now };
  for (const item of data.facts) {
    const subject = item.subjects.find((one) => subjectId(one.key) === id);
    if (subject) return { kind: "subject", subject };
  }
  return null;
}

const sourceWords: Record<MemorySource["kind"], string> = {
  channel: "a channel",
  team: "Tasks",
  page: "a page",
  chat: "your chat with an agent",
  job: "a Bot's job",
};

/** Where a fact was learned, such as `#launch`, or what kind of place it was once that is gone. */
export const sourceName = (source: MemorySource): string =>
  source.label || sourceWords[source.kind];

const listed = (names: string[]) =>
  names.length < 2
    ? names.join("")
    : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;

/** Who can see a fact, and why. */
export function whoSees(fact: MemoryFact, spaceName: string): string {
  if (fact.shared) {
    const places = [...new Set(fact.sources.map(sourceName))].slice(0, 3);
    return places.length
      ? `Everyone in ${spaceName}, because they can open ${listed(places)}`
      : `Everyone in ${spaceName}`;
  }
  const fromSpace = fact.sources.some((source) => source.kind !== "chat" && source.kind !== "job");
  return fromSpace
    ? "Only you, because you made it private"
    : "Only you, because it came from your own chats";
}

/** Whether a private fact came from somewhere the whole Space can open, so it can be shared again. */
export const canShare = (fact: MemoryFact): boolean =>
  !fact.shared &&
  Boolean(fact.space_id) &&
  fact.sources.some((source) => ["channel", "team", "page"].includes(source.kind));

/** Whether a refresh that was asked for hasn't been answered yet. */
export const isRefreshing = (refresh: MemoryRefresh): boolean =>
  Boolean(refresh.asked_at) &&
  Date.parse(refresh.asked_at ?? "") > Date.parse(refresh.last_at ?? "1970-01-01");

export const refreshChoices = [
  { minutes: 0, label: "Off" },
  { minutes: 15, label: "Every 15 minutes" },
  { minutes: 60, label: "Every hour" },
  { minutes: 360, label: "Every 6 hours" },
  { minutes: 1440, label: "Every day" },
] as const;

export const refreshLimits = [10_000, 20_000, 50_000] as const;

export const pageNames = {
  chats: "Chats",
  tasks: "Tasks",
  library: "Library",
  work: "Work",
  bots: "Bots",
  calendar: "Calendar",
} as const;
