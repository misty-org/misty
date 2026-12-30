import { askBuild } from "./build_requests";

/** What a chat asked to be woken for. */
export type ChatWait = {
  id: string;
  kind: "time" | "command" | "chat";
  /** What the agent wants to do then, in its own words. */
  note: string;
  created_at: number;
  /** For a time: when, in seconds. */
  due_at: number | null;
  /** For a command: what runs, and until when it may. */
  command: string;
  ends_by: number | null;
  /** For a chat: the one it waits for. */
  chat: string;
};

/** The same request again and again, until the owner stops it, a time comes or the agent says it is finished. */
export type ChatLoop = {
  prompt: string;
  /** Left out when the agent picks its own pace. */
  every_minutes: number | null;
  until: number;
  round: number;
  next_at: number | null;
  state: "running" | "ended";
  /** Why it ended, in words for the owner. */
  why: string;
};

export type ChatGoalState = "active" | "paused" | "reached" | "blocked" | "used_up";

export type ChatGoal = {
  objective: string;
  state: ChatGoalState;
  /** Why it is paused, blocked or waiting, in words for the owner. */
  why: string;
  /** Set while it waits for a timer, a command, another chat or a pull request's checks. */
  waiting: boolean;
  token_budget: number | null;
  tokens: number;
  turns: number;
  started_at: number;
  seconds: number;
};

export type ChatLimit = {
  /** Left out when there is no limit of that kind. */
  tokens: number | null;
  cost_usd: number | null;
};

export type ChatSpent = {
  tokens: number;
  /** Null when this chat's agent doesn't say what it costs. */
  cost_usd: number | null;
};

/** What Misty does by itself in one chat. */
export type ChatWork = {
  conversation: string;
  waits: ChatWait[];
  loop: ChatLoop | null;
  goal: ChatGoal | null;
  limit: ChatLimit;
  spent: ChatSpent;
  /** A limit in money works only for an agent that says what it costs. */
  tells_cost: boolean;
  /** Why the chat takes no more turns until its limit is raised. Null while it may go on. */
  paused: string | null;
};

/** The short form a list needs for each of its chats. */
export type ChatWorkMark = {
  waits: number;
  loop: boolean;
  goal: ChatGoalState | null;
  paused: string | null;
  /** Its last turn failed, and none has gone well since. */
  failed: boolean;
};

/** `first_message` is the owner's message that starts it. Send it like any other message. */
export type StartedWork = ChatWork & { first_message: string | null };

/** A chat the background program started by itself. */
export type NewBuildChat = {
  id: string;
  title: string;
  engine: string;
  model: string;
  effort: string;
  mode: "ask" | "approved_ahead" | "bypass";
  /** The repository's own folder, and where the chat works: that folder or a worktree of it. */
  folder: string;
  checkout: string;
  branch: string;
  base_branch: string;
  parent: string;
  started_by: "swarm" | "automation" | "command";
  instructions: string;
  space_ids: string[];
};

/** What `followBuild("chats", …)` says. */
export type ChatChange =
  | { type: "state"; conversation: string }
  | { type: "new_chat"; chat: NewBuildChat }
  | { type: "handed_over" };

type Host = string | null | undefined;
const ask = <T>(name: string, fields: Record<string, unknown>, host?: Host) =>
  askBuild<T>("chats", { ask: name, ...fields }, host);

export const chatWork = (conversation: string, host?: Host) =>
  ask<ChatWork>("state", { conversation }, host);

/** For at most 500 chats of one computer at a time. A chat with nothing going on is left out. */
export const chatWorkMarks = async (conversations: string[], host?: Host) =>
  (await ask<{ chats: Record<string, ChatWorkMark> }>("states", { conversations }, host)).chats;

/** Takes back one thing the chat waits for. A command that still runs is stopped. */
export const cancelWait = (conversation: string, id: string, host?: Host) =>
  ask<ChatWork>("wake_cancel", { conversation, id }, host);

export type LoopSetup = { prompt: string; every_minutes: number | null; until: number | null };

export const setLoop = (conversation: string, loop: LoopSetup, host?: Host) =>
  ask<StartedWork>("loop_set", { conversation, ...loop }, host);
export const loopState = async (conversation: string, host?: Host) =>
  (await ask<{ loop: ChatLoop | null }>("loop_state", { conversation }, host)).loop;
export const stopLoop = (conversation: string, host?: Host) =>
  ask<ChatWork>("loop_stop", { conversation }, host);

export type GoalSetup = { objective: string; token_budget: number | null };

export const setGoal = (conversation: string, goal: GoalSetup, host?: Host) =>
  ask<StartedWork>("goal_set", { conversation, ...goal }, host);
export const goalState = async (conversation: string, host?: Host) =>
  (await ask<{ goal: ChatGoal | null }>("goal_state", { conversation }, host)).goal;
export const pauseGoal = (conversation: string, host?: Host) =>
  ask<ChatWork>("goal_pause", { conversation }, host);
export const resumeGoal = (conversation: string, host?: Host) =>
  ask<ChatWork>("goal_resume", { conversation }, host);
export const clearGoal = (conversation: string, host?: Host) =>
  ask<ChatWork>("goal_clear", { conversation }, host);

/** Raising or removing a limit lets the chat go on with what it held back. */
export const setChatLimit = (conversation: string, limit: ChatLimit, host?: Host) =>
  ask<ChatWork>("limit_set", { conversation, ...limit }, host);

export const newBuildChats = async (host?: Host) =>
  (await ask<{ chats: NewBuildChat[] }>("new_chats", {}, host)).chats;
export const newBuildChatsShown = (ids: string[], host?: Host) =>
  ask<{ ok: true }>("new_chats_shown", { ids }, host);

/** A session of an agent in the owner's terminal, given to Misty with `misty hand-over`. */
export type HandedSession = {
  id: string;
  engine: "claude" | "codex";
  session: string;
  /** Its file, from the folder the agent keeps its sessions in. */
  path: string;
  folder: string;
  title: string;
};

export const handedSessions = async () =>
  (await ask<{ sessions: HandedSession[] }>("handed_over", {})).sessions;

export const handedSessionsTaken = (ids: string[]) =>
  ask<{ ok: true }>("handed_over_taken", { ids });
