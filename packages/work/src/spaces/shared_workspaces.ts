import type { ServerRequest } from "../conversation/conversations_api";
import { readSavedTurn, type ConversationTurn } from "../conversation/saved_turns";
import { wireList, wireOf, wireText } from "../wire_fields";

/** The Space event that says a shared workspace, its queue or one of its turns changed. */
export const sharedWorkspaceTopic = "shared_workspace";

export interface SharedMember {
  user_id: string;
  device_id: string;
  device_name: string;
  project_ready: boolean;
  /** The version of the setup steps this person approved and ran. 0 is none. */
  setup_version: number;
  agent_ready: boolean;
  ready: boolean;
  online: boolean;
}

/** One program with its arguments that a new checkout needs, such as `npm ci`. */
export interface SetupStep {
  argv: string[];
}

export interface SharedWorkspace {
  id: string;
  space_id: string;
  name: string;
  repo_url: string;
  base_branch: string;
  branch: string;
  setup: SetupStep[];
  /** 1 for a new workspace, one more each time the steps change. */
  setup_version: number;
  engine_id: string;
  created_by: string;
  state: "active" | "stopped";
  stop_reason: string;
  stopped_by_turn: string;
  created_at: string;
  archived_at?: string;
  running?: boolean;
  members: SharedMember[];
  online: string[];
}

export interface SharedChat {
  id: string;
  title: string;
  created_by: string;
  created_at: string;
}

export type SharedTurnState = "queued" | "running" | "done" | "failed" | "canceled" | "skipped";

/** One message in a shared workspace. It runs on its sender's computer when its turn comes. */
export interface SharedTurn {
  id: string;
  chat_id: string;
  user_id: string;
  device_id: string;
  engine_id: string;
  text: string;
  state: SharedTurnState;
  reason: string;
  /** Who stopped it or took it out of the queue, when the server says. */
  canceled_by?: string;
  position: number;
  turn?: ConversationTurn;
  commit: string;
  change: number;
  created_at: string;
  started_at?: string;
  finished_at?: string;
}

/** One of the creator's own chats, as everyone in the workspace will see it. */
export interface ChatToShare {
  id: string;
  title: string;
  turns: { id: string; text: string; document: unknown; created_at: string }[];
}

const workspaceOf = (value: unknown): SharedWorkspace => {
  const raw = wireOf(value);
  return {
    ...(raw as unknown as SharedWorkspace),
    setup: wireList(raw.setup),
    setup_version: Number(raw.setup_version) || 0,
    members: wireList<SharedMember>(raw.members).map((member) => ({
      ...member,
      setup_version: Number(member.setup_version) || 0,
    })),
    online: wireList(raw.online),
    stop_reason: wireText(raw.stop_reason),
    stopped_by_turn: wireText(raw.stopped_by_turn),
    archived_at: wireText(raw.archived_at) || undefined,
    ...(typeof raw.running === "boolean" ? { running: raw.running } : {}),
  };
};

const turnOf = (value: unknown): SharedTurn => {
  const raw = wireOf(value);
  return {
    ...(raw as unknown as SharedTurn),
    reason: wireText(raw.reason),
    commit: wireText(raw.commit),
    turn: (raw.document ? readSavedTurn(raw.document) : null) ?? undefined,
  };
};

const id = encodeURIComponent;
const send = (method: string, body: unknown = {}) => ({ method, body: JSON.stringify(body) });

export function createSharedWorkspacesApi(request: ServerRequest) {
  const all = (space: string) => `/spaces/${id(space)}/shared-workspaces`;
  const one = (space: string, workspace: string) => `${all(space)}/${id(workspace)}`;
  return {
    list: async (space: string) =>
      wireList<unknown>(wireOf(await request(all(space))).workspaces).map(workspaceOf),
    get: async (space: string, workspace: string) =>
      workspaceOf(await request(one(space, workspace))),
    create: async (
      space: string,
      input: Pick<
        SharedWorkspace,
        "id" | "name" | "repo_url" | "base_branch" | "branch" | "setup" | "engine_id"
      > & { chats: ChatToShare[] },
    ) => workspaceOf(await request(all(space), send("POST", input))),
    change: async (
      space: string,
      workspace: string,
      change: {
        name?: string;
        setup?: SetupStep[];
        engine_id?: string;
        archived?: boolean;
        state?: "active";
      },
    ) => workspaceOf(await request(one(space, workspace), send("PATCH", change))),
    /** Says how far this person's computer is with joining. */
    join: async (
      space: string,
      workspace: string,
      progress: Pick<SharedMember, "device_id" | "project_ready" | "setup_version" | "agent_ready">,
    ) => workspaceOf(await request(`${one(space, workspace)}/me`, send("PUT", progress))),
    leave: (space: string, workspace: string) =>
      request<void>(`${one(space, workspace)}/me`, { method: "DELETE" }),
    chats: async (space: string, workspace: string) =>
      wireList<SharedChat>(wireOf(await request(`${one(space, workspace)}/chats`)).chats),
    startChat: (space: string, workspace: string, chat: { id: string; title: string }) =>
      request<SharedChat>(`${one(space, workspace)}/chats`, send("POST", chat)),
    turns: async (
      space: string,
      workspace: string,
      chat: string,
      which: { before?: string; after_change?: number; limit?: number } = {},
    ) => {
      const query = Object.entries(which)
        .filter(([, value]) => value !== undefined)
        .map(([name, value]) => `${name}=${id(String(value))}`)
        .join("&");
      const path = `${one(space, workspace)}/chats/${id(chat)}/turns`;
      const answer = wireOf(await request(query ? `${path}?${query}` : path));
      return {
        turns: wireList<unknown>(answer.turns).map(turnOf),
        hasMore: answer.has_more === true,
      };
    },
    /** Every message that waits or runs, in the order they run, from all of its chats. */
    queue: async (space: string, workspace: string) =>
      wireList<unknown>(wireOf(await request(`${one(space, workspace)}/queue`)).turns).map(turnOf),
    ask: async (
      space: string,
      workspace: string,
      turn: { id: string; chat_id: string; text: string; engine_id: string },
    ) => turnOf(await request(`${one(space, workspace)}/turns`, send("POST", turn))),
    order: (space: string, workspace: string, turnIds: readonly string[]) =>
      request<void>(`${one(space, workspace)}/queue`, send("PUT", { turn_ids: turnIds })),
    cancel: (space: string, workspace: string, turn: string) =>
      request<void>(`${one(space, workspace)}/turns/${id(turn)}/cancel`, send("POST")),
  };
}

export type SharedWorkspacesApi = ReturnType<typeof createSharedWorkspacesApi>;

/** A reason is a short code, and sometimes a sentence after it: `push_failed: You can't push here.` */
export function readReason(reason: string): { code: string; line: string } {
  const at = reason.indexOf(":");
  return at < 0
    ? { code: reason.trim(), line: "" }
    : { code: reason.slice(0, at).trim(), line: reason.slice(at + 1).trim() };
}

/** Why the queue stands still, and what to do about it. */
const stops: Record<string, { title: string; line: string }> = {
  pull_failed: {
    title: "Changes don't fit together",
    line: "Someone's changes touch the same lines. Fix the files on the computer that ran this turn, then carry on.",
  },
  push_failed: {
    title: "The change wasn't sent",
    line: "The shared branch didn't take it. Check that the branch isn't protected and that you can push to it.",
  },
  secret_found: {
    title: "A secret is in the change",
    line: "Nothing was sent. Take it out of the files, then carry on.",
  },
  lost: {
    title: "A computer stopped answering",
    line: "Its turn ended before it was done. Its files are still on that computer.",
  },
};

export function stopWords(reason: string): { title: string; line: string; detail: string } {
  const { code, line } = readReason(reason);
  const known = stops[code] ?? {
    title: "This workspace stopped",
    line: "A turn didn't finish. Look at what happened, then carry on.",
  };
  return { ...known, detail: line };
}

/** Why a message didn't run to its end, for everyone who reads the chat. */
const turnReasons: Record<string, (name: string) => string> = {
  offline: (name) => `${name}'s computer was offline.`,
  computer_offline: (name) => `${name}'s computer was offline.`,
  not_ready: (name) => `${name}'s computer isn't ready for this workspace.`,
  setup_changed: (name) => `The setup steps changed, so ${name} has to look at them again.`,
  agent_missing: (name) => `The agent isn't installed or signed in on ${name}'s computer.`,
  checkout_missing: (name) => `The project isn't on ${name}'s computer anymore.`,
  left: (name) => `${name} left this workspace.`,
  interrupted: (name) => `Misty closed on ${name}'s computer.`,
  agent_failed: () => "The agent stopped with an error.",
  pull_failed: () => "The changes didn't fit together.",
  push_failed: () => "The change wasn't sent to the shared branch.",
  secret_found: () => "A secret was in the change, so nothing was sent.",
  lost: (name) => `${name}'s computer stopped answering.`,
};

const sentence = (text: string) => (/[.!?]$/.test(text) ? text : `${text}.`);

/** Nothing for a turn that waits, runs or went well. */
export function turnNote(turn: Pick<SharedTurn, "state" | "reason">, name: string): string {
  if (turn.state !== "skipped" && turn.state !== "failed" && turn.state !== "canceled") return "";
  if (turn.state === "canceled") return "Stopped. What it did until then was kept.";
  const { code, line } = readReason(turn.reason);
  const why = line || turnReasons[code]?.(name) || (/\s/.test(code) ? code : "");
  const lead = turn.state === "skipped" ? "Skipped." : "Didn't finish.";
  return why ? `${lead} ${sentence(why)}` : lead;
}

const timeOf = (at: string | undefined) => Date.parse(at ?? "") || 0;

/** When a turn ran, or else when it was sent. */
export const turnTime = (turn: SharedTurn) =>
  timeOf(turn.started_at) || timeOf(turn.finished_at) || timeOf(turn.created_at);

/** Turns by their id, with newer versions replacing older ones, in the order they were sent. */
export function mergeTurns(
  known: readonly SharedTurn[],
  fresh: readonly SharedTurn[],
): SharedTurn[] {
  const byId = new Map(known.map((turn) => [turn.id, turn]));
  for (const turn of fresh) {
    const old = byId.get(turn.id);
    if (!old || turn.change >= old.change) byId.set(turn.id, turn);
  }
  return [...byId.values()].sort(
    (a, b) => timeOf(a.created_at) - timeOf(b.created_at) || a.id.localeCompare(b.id),
  );
}

/** A person's own row in a workspace, once they joined it. */
export const memberOf = (workspace: SharedWorkspace, userId: string) =>
  workspace.members.find((member) => member.user_id === userId);

/** What is left before someone can send a message here. */
export function joiningSteps(workspace: SharedWorkspace, userId: string) {
  const me = memberOf(workspace, userId);
  return {
    computer: Boolean(me?.device_id),
    project: Boolean(me?.project_ready),
    setup: Boolean(me?.device_id) && me?.setup_version === workspace.setup_version,
    agent: Boolean(me?.agent_ready),
    ready: Boolean(me?.ready),
  };
}

/** The queue as the server wants it after a move: only messages that still wait, in their new order. */
export function orderAfterMove(
  queue: readonly Pick<SharedTurn, "id" | "state">[],
  moved: string,
  target: string,
  after: boolean,
): string[] {
  const waiting = queue.flatMap((turn) => (turn.state === "queued" ? [turn.id] : []));
  if (moved === target || !waiting.includes(moved)) return waiting;
  const rest = waiting.filter((turn) => turn !== moved);
  const at = rest.indexOf(target);
  // The running turn is never passed, so a drop on it goes first.
  rest.splice(at < 0 ? 0 : at + (after ? 1 : 0), 0, moved);
  return rest;
}

const shellSigns = new Set(["&&", "||", "|", ";", "&", ">", ">>", "<"]);
const quoted = /"([^"]*)"|'([^']*)'/g;

/**
 * One typed line as a program and its arguments, with quotes kept together: `npm run "build all"`.
 * No shell reads it, so a line that joins commands or leaves a quote open is refused.
 */
export function readStep(line: string): SetupStep | null {
  if (/["']/.test(line.replace(quoted, ""))) return null;
  const argv = (line.match(/(?:"[^"]*"|'[^']*'|[^\s"'])+/g) ?? []).map((part) =>
    part.replace(quoted, (_, double?: string, single?: string) => double ?? single ?? ""),
  );
  return argv.length && !argv.some((part) => shellSigns.has(part)) ? { argv } : null;
}

/** Steps typed one on each line, or the first line that isn't one program with its arguments. */
export function readSteps(text: string): { steps: SetupStep[]; wrong?: string } {
  const steps: SetupStep[] = [];
  for (const line of text.split("\n").map((typed) => typed.trim())) {
    if (!line) continue;
    const step = readStep(line);
    if (!step) return { steps, wrong: line };
    steps.push(step);
  }
  return { steps };
}

export const writeStep = ({ argv }: SetupStep) =>
  argv
    .map((part) =>
      /^[^\s"']+$/.test(part) ? part : part.includes('"') ? `'${part}'` : `"${part}"`,
    )
    .join(" ");

export const writeSteps = (steps: readonly SetupStep[]) => steps.map(writeStep).join("\n");
