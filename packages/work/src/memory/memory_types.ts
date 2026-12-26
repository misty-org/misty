export interface MemorySubject {
  key: string;
  kind: "person" | "project" | "topic";
  name: string;
}

export interface MemorySource {
  kind: "channel" | "team" | "page" | "chat" | "job";
  place_id: string;
  item_id?: string;
  /** What the place is called, such as `#launch`. Empty once it is gone. */
  label: string;
  happened_at: string;
}

/** One thing agents know, with where it came from and what it replaced. */
export interface MemoryFact {
  id: string;
  owner_user_id: string;
  owner_name: string;
  mine: boolean;
  space_id?: string;
  shared: boolean;
  statement: string;
  origin: "you" | "agent" | "website";
  needs_look?: boolean;
  learned_at: string;
  revision: number;
  uses: number;
  subjects: MemorySubject[];
  sources: MemorySource[];
  before: { id: string; statement: string; until: string }[];
}

export interface MemoryFactPatch {
  statement?: string;
  private?: boolean;
  needs_look?: boolean;
  revision?: number;
}

/** One dated line for a finished chat or Bot job. */
export interface MemoryEvent {
  id: string;
  kind: "chat" | "job";
  source_id: string;
  title: string;
  line: string;
  state: string;
  happened_at: string;
}

export interface MemoryEventDetail extends MemoryEvent {
  turns: { asked: string; answered?: string; happened_at: string }[];
  outside?: boolean;
}

export interface MemoryGraphFact {
  id: string;
  statement: string;
  owner_name: string;
  mine: boolean;
  shared: boolean;
  needs_look?: boolean;
  learned_at: string;
  /** When a newer fact took its place. */
  until?: string;
  subjects: MemorySubject[];
  /** The person's own chats and jobs it came from. */
  chats: string[];
}

export interface MemoryHowTo {
  id: string;
  title: string;
  path: string;
  mine: boolean;
  owner_name: string;
  shared: boolean;
  created_at: string;
  updated_at: string;
}

/** A chat or job that is going on, with the memories it loaded. */
export interface MemoryNow {
  session_id: string;
  job_id?: string;
  title: string;
  state: "running" | "needs_you";
  since: string;
  uses: string[];
}

/** A how-to Misty asks to keep. */
export interface MemoryOffer {
  id: string;
  title: string;
  content: string;
  reason: string;
  created_at: string;
}

/** How memory fills itself. No computer chosen means the first one that asks does it. */
export interface MemoryRefresh {
  every_minutes: number;
  device_id: string;
  engine_id: string;
  model: string;
  token_limit: number;
  asked_at?: string;
  last_at?: string;
  last_state: "" | "nothing_new" | "learned" | "failed";
  last_learned: number;
  last_tokens: number;
}

export interface MemoryRefreshPatch {
  every_minutes?: number;
  device_id?: string;
  engine_id?: string;
  model?: string;
  token_limit?: number;
  /** Asks the chosen computer to refresh as soon as it can. */
  now?: boolean;
}

/** Everything the Memory page draws. A fact's details are read one at a time. */
export interface MemoryGraphData {
  space_id: string;
  facts: MemoryGraphFact[];
  events: MemoryEvent[];
  how_tos: MemoryHowTo[];
  now: MemoryNow[];
  offers: MemoryOffer[];
  refresh: MemoryRefresh;
}

export interface MemoryHit {
  kind: "fact" | "event" | "how_to";
  id: string;
  line: string;
  when: string;
  owner_name?: string;
  needs_look?: boolean;
}

export type MemoryPlaceKind = "channel" | "team" | "page";

export interface MemoryPlace {
  kind: MemoryPlaceKind;
  id: string;
  name: string;
  remember: boolean;
  can_change: boolean;
}

export type MemoryPageName = "chats" | "tasks" | "library" | "work" | "bots" | "calendar";

/** What agents may remember from one page of a Space, written by the server from the real switches. */
export interface PermissionDocument {
  page: MemoryPageName;
  version: string;
  shared: string;
  own: string;
  never: string;
  places: MemoryPlace[];
  text: string;
}
