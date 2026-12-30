import type { RequestAnswer } from "../host/host_types";
import type { ApprovalOption, Question, RequestKind } from "../turns/turn_item_types";
import { askBuild } from "./build_requests";
import type { MachineSize } from "./machines";

/** The chat that plans has this name wherever one of a swarm's chats is named. */
export const COORDINATOR = "coordinator";

export type SwarmState = "running" | "paused" | "stopped" | "finished" | "apart";

export type SwarmPartState =
  /** Waits for the parts it depends on. */
  | "waiting"
  /** In line for a free place. */
  | "queued"
  | "preparing"
  | "working"
  /** Asked something and waits for the answer. */
  | "asking"
  /** Waits for a time, a command or agents of its own. */
  | "resting"
  /** Waits for a usage limit, a connection or the coordinator. */
  | "held"
  | "done"
  | "blocked"
  | "failed"
  | "stopped"
  /** A chat that joined and has nothing to do yet. */
  | "idle";

export type SwarmSetup = {
  /** How many chats work at once. The rest wait in line. */
  max_running: number;
  /** For all chats of the swarm together. */
  token_limit: number | null;
  /** Empty when the coordinator picks one for each chat. */
  engine: string;
  model: string;
  effort: string;
  place: "worktree" | "machine";
  /** Empty for the usual size. */
  machine_size: MachineSize | "";
  /** What every chat of the swarm is told, from its owner. */
  instructions: string;
};

export type SwarmBrief = {
  id: string;
  title: string;
  state: SwarmState;
  /** Why it doesn't run. */
  why: string;
  /** It paused at its token limit, and goes on when that is raised. */
  at_limit: boolean;
  /** The conversation of the chat that plans. */
  coordinator: string;
  parts: number;
  done: number;
  working: number;
  /** How many things wait for its owner. */
  needs_you: number;
  tokens: number;
  token_limit: number | null;
  pinned: boolean;
  section: string;
  position: number;
  created_at: number;
  ended_at: number | null;
};

/** A chat of a swarm: its conversation, its part and how that stands. */
export type SwarmChat = [conversation: string, part: string, state: SwarmPartState];

export type ListedSwarm = SwarmBrief & { chats: SwarmChat[] };

/** In a very big plan the texts are shorter, and what is optional here is left out. `swarmPart` has all of it. */
export type SwarmPart = {
  id: string;
  title: string;
  state: SwarmPartState;
  why: string;
  depends_on: string[];
  engine: string;
  model?: string;
  conversation: string;
  branch?: string;
  /** Its work is in the swarm's own branch. */
  joined: boolean;
  started: boolean;
  /** It was an ordinary chat before it joined. */
  own_chat: boolean;
  tokens: number;
  /** When it tries again, for one that waits for a limit or a connection. */
  retry_at: number | null;
  started_at?: number | null;
  ended_at?: number | null;
  pinned: boolean;
  section?: string;
  position: number;
};

export type SwarmDetails = SwarmBrief & {
  /** Shortened. `swarmTexts` has it whole. */
  goal: string;
  setup: SwarmSetup;
  /** Places taken now, of `setup.max_running`. */
  taken: number;
  /** The swarm's own branch, and the one it began from. */
  branch: string;
  base_branch: string;
  checkout: string;
  folder: string;
  /** Its owner stopped the chat that plans. It goes on when they write to it. */
  coordinator_rests: boolean;
  /** Its agent, empty before its first message. */
  coordinator_engine: string;
  coordinator_tokens: number;
  /** Null before the first check. */
  checks_passed: boolean | null;
  most_running: number;
  most_parts: number;
  plan: SwarmPart[];
};

export type SwarmReport = {
  outcome: "done" | "blocked";
  summary: string;
  not_checked: string;
  at: number;
};

export type SwarmPartDetails = SwarmPart & {
  work: string;
  /** One on each line: the files only it changes, and the ones it changed that aren't its own. */
  files: string;
  strayed: string;
  checkout: string;
  report: SwarmReport | null;
};

export type SwarmAsk =
  /** Something only the owner can decide. It stays until it is answered. */
  | { kind: "decision"; id: string; part: string; text: string; options: string[]; at: number }
  /** `asked` is null when it is too long to show here. It is answered in its chat then. */
  | {
      kind: "approval";
      id: string;
      part: string;
      conversation: string;
      asked: {
        kind: RequestKind;
        prompt: string;
        reason: string | null;
        options: ApprovalOption[];
      } | null;
      at: number;
    }
  | {
      kind: "question";
      id: string;
      part: string;
      conversation: string;
      asked: Question[] | null;
      at: number;
    }
  /** What Misty itself asks before an agent uses one of its tools. The owner's device signs the answer. */
  | { kind: "misty"; id: string; part: string; conversation: string; text: string };

export type SwarmNote = {
  name: string;
  kind: "note" | "rule";
  text: string;
  by: "owner" | "coordinator";
  updated_at: number;
};

export type SwarmCheck = {
  command: string;
  state: "passed" | "failed" | "not_run";
  output: string;
  at: number;
};

export type SwarmResult = {
  summary: string;
  not_checked: string;
  branch: string;
  checkout: string;
  checks: SwarmCheck[];
};

export type SwarmTemplate = {
  id: string;
  name: string;
  /** False for the ones Misty comes with. */
  own: boolean;
  setup: SwarmSetup;
  rules: string[];
  parts: { id: string; title: string; depends_on: string[] }[];
};

type Host = string | null | undefined;
type InSwarm = { swarm: string };
type Done = { ok: true };

const ask = <T>(name: string, fields: Record<string, unknown>, host: Host) =>
  askBuild<T>("swarms", { ...fields, ask: name }, host);

/** An answer has to stay small on its way to a phone, so a long list comes in pages. */
async function whole<T>(
  name: string,
  fields: Record<string, unknown>,
  list: string,
  host: Host,
): Promise<T[]> {
  const all: T[] = [];
  let after: number | null = 0;
  while (after !== null) {
    const page: Record<string, unknown> = await ask(name, { ...fields, after }, host);
    all.push(...(page[list] as T[]));
    const next = page.next as number | null;
    after = next !== null && next > after ? next : null;
  }
  return all;
}

/** Every swarm of its owner on that computer, with the chats that belong to it. */
export const listSwarms = (host?: Host) => whole<ListedSwarm>("list", {}, "swarms", host);

export const swarmOf = (conversation: string, host?: Host) =>
  ask<{ swarm: string | null; part: string | null }>("of", { conversation }, host);

/** Makes a chat the coordinator of a new swarm. Then `first_message` is sent in it as its owner's. */
export const startSwarm = (
  asked: {
    conversation: string;
    goal: string;
    title?: string;
    template?: string;
    /** For a chat without a message yet, and only from the app on its own computer. */
    folder?: string;
  } & Partial<SwarmSetup>,
  host?: Host,
) =>
  ask<{
    swarm: string;
    /** The folder has work that isn't committed, which the swarm's chats don't have. */
    unsaved: boolean;
    first_message: string;
  }>("start", asked, host);

export const swarmState = (asked: InSwarm, host?: Host) => ask<SwarmDetails>("state", asked, host);

export const swarmTexts = (asked: InSwarm, host?: Host) =>
  ask<{ goal: string; goal_cut: boolean; instructions: string }>("texts", asked, host);

export const swarmPart = (asked: InSwarm & { part: string }, host?: Host) =>
  ask<SwarmPartDetails>("part", asked, host);

/** Everything that waits for the owner, from all chats of the swarm. */
export const swarmAsks = (asked: InSwarm, host?: Host) =>
  whole<SwarmAsk>("asks", asked, "asks", host);

export const swarmNotes = (asked: InSwarm, host?: Host) =>
  whole<SwarmNote>("notes", asked, "notes", host);

/** Writes a note or a rule, or changes the one with this name. */
export const setSwarmNote = (
  asked: InSwarm & { name?: string; kind: SwarmNote["kind"]; text: string },
  host?: Host,
) => ask<{ name: string }>("set_note", asked, host);

export const removeSwarmNote = (asked: InSwarm & { name: string }, host?: Host) =>
  ask<Done>("remove_note", asked, host);

export const swarmResult = (asked: InSwarm, host?: Host) => ask<SwarmResult>("result", asked, host);

/** Changes what is named and leaves the rest. */
export const changeSwarm = (
  asked: InSwarm & { title?: string; goal?: string } & Partial<SwarmSetup>,
  host?: Host,
) => ask<Done>("set", asked, host);

/** Nothing new starts. What works goes on to the end of its turn. */
export const pauseSwarm = (asked: InSwarm, host?: Host) => ask<Done>("pause", asked, host);
export const resumeSwarm = (asked: InSwarm, host?: Host) => ask<Done>("resume", asked, host);
/** Ends every chat of the swarm at once, also the ones in line. */
export const stopSwarm = (asked: InSwarm, host?: Host) => ask<Done>("stop", asked, host);

export const stopSwarmPart = (asked: InSwarm & { part: string }, host?: Host) =>
  ask<Done>("stop_part", asked, host);
export const startSwarmPart = (asked: InSwarm & { part: string; words?: string }, host?: Host) =>
  ask<Done>("start_part", asked, host);

/** Lets an ordinary chat work in the swarm. It keeps its folder and its branch. */
export const addSwarmChat = (
  asked: InSwarm & { conversation: string; title: string; work?: string },
  host?: Host,
) => ask<{ part: string }>("add_chat", asked, host);
/** Makes one chat an ordinary one again. */
export const removeSwarmPart = (asked: InSwarm & { part: string }, host?: Host) =>
  ask<Done>("remove_part", asked, host);
/** Makes all its chats ordinary ones. `bringSwarmTogether` undoes it. */
export const takeSwarmApart = (asked: InSwarm, host?: Host) => ask<Done>("apart", asked, host);
export const bringSwarmTogether = (asked: InSwarm, host?: Host) =>
  ask<Done>("together", asked, host);

/** Pins, the order and the section, of the swarm or of one of its chats. `order` sets that of all its chats. */
export const arrangeSwarm = (
  asked: InSwarm & {
    part?: string;
    pinned?: boolean;
    position?: number;
    section?: string;
    order?: string[];
  },
  host?: Host,
) => ask<Done>("arrange", asked, host);

export const decideInSwarm = (asked: InSwarm & { id: string; answer: string }, host?: Host) =>
  ask<Done>("decide", asked, host);

/** Answers what an agent asks, the way its own chat does. */
export const answerInSwarm = (
  asked: InSwarm & {
    conversation: string;
    id: string;
    answer: RequestAnswer;
  },
  host?: Host,
) => ask<Done>("approve", asked, host);

export const swarmTemplates = (host?: Host) =>
  whole<SwarmTemplate>("templates", {}, "templates", host);

/** Keeps a template: from a swarm with its plan and rules, or a change of one that is there. */
export const saveSwarmTemplate = (
  asked: { id?: string; name: string; swarm?: string; rules?: string[] } & Partial<SwarmSetup>,
  host?: Host,
) => ask<{ id: string }>("save_template", asked, host);

export const removeSwarmTemplate = (asked: { id: string }, host?: Host) =>
  ask<Done>("remove_template", asked, host);
/** Brings back the one that was removed last. */
export const restoreSwarmTemplate = (asked: { id: string }, host?: Host) =>
  ask<Done>("restore_template", asked, host);
