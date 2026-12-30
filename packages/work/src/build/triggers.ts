import { askBuild } from "./build_requests";

/** What a workflow can start on, by the type of its first block. */
export type TriggerKind =
  "github_trigger" | "linear_trigger" | "slack_trigger" | "sentry_trigger" | "chat_trigger";

/** What each kind can wait for. */
export const triggerEvents = {
  github_trigger: ["opened", "updated", "merged", "review", "check_failed"],
  linear_trigger: ["created", "changed", "labelled", "assigned"],
  slack_trigger: ["mention", "message", "reaction"],
  sentry_trigger: ["new", "returning"],
  chat_trigger: ["any", "done", "failed"],
} as const satisfies Record<TriggerKind, readonly string[]>;

/** The service whose account a kind uses. A finished chat needs none. */
export const triggerService: Record<TriggerKind, string | null> = {
  github_trigger: "github_v3",
  linear_trigger: "linear_v2",
  slack_trigger: "slack_v2",
  sentry_trigger: "sentry_v2",
  chat_trigger: null,
};

/** A block of a live workflow that waits for something to happen. */
export interface TriggerInfo {
  workflowId: string;
  workflowName: string;
  block: string;
  kind: TriggerKind;
  event: string | null;
  /** Who may start it besides the owner. When it is empty, nothing anyone else does starts it. */
  people: string[];
  lookedAt: number | null;
  /** Why it can't listen right now, in words for the person. */
  error: string | null;
  accountName: string | null;
  lastAt: number | null;
}

/** Something that would have started a workflow and didn't. It never runs by itself. */
export interface MissedStart {
  workflowId: string;
  workflowName: string;
  block: string;
  key: string;
  kind: TriggerKind | "schedule";
  title: string;
  at: number;
  why: string | null;
  canRun: boolean;
  /** How many set times passed, for a schedule. */
  times: number | null;
  until: number | null;
  url: string | null;
}
export type MissedKey = Pick<MissedStart, "workflowId" | "block" | "key">;

/** An answer that waits for the person, because its agent may not reply there by itself. */
export interface ReplyDraft {
  id: string;
  /** The Build chat it comes from. */
  chat: string;
  workflowId: string;
  workflowName: string | null;
  title: string;
  text: string;
  /** Why it wasn't sent, when it was tried. */
  why: string | null;
  at: number;
  account: string;
  place: string;
  placeName: string | null;
  url: string | null;
}

/** A channel or team that work came from, and whether agents reply there by themselves. */
export interface ReplyPlace {
  account: string;
  accountName: string;
  place: string;
  service: "slack" | "linear";
  name: string;
  replies: boolean;
}

export interface QuestionField {
  id: string;
  name: string;
  type: string;
  description?: string;
  value?: string;
}

/** What a run waits for. `folder` asks where an agent should work, the others whether to go on. */
export interface RunQuestion {
  key: string;
  kind?: "folder";
  message?: string;
  /** What it is about, such as the message that started it. */
  display?: string;
  fields?: QuestionField[];
  folders?: OpenFolder[];
}
export interface WaitingRun {
  run: string;
  workflowId: string;
  workflowName: string;
  startedAt: number;
  question: RunQuestion;
}
export type RunAnswer =
  { folder: string } | { approved: boolean; note?: string; values?: Record<string, unknown> };

export interface OpenFolder {
  path: string;
  name: string;
}

export interface TriggerAccount {
  id: string;
  service: string;
  name: string;
}

/** Which folder a chat works in. When none fits, or two do, Misty asks. */
export interface FolderChoice {
  folder: string;
  when: "any" | "channel" | "label" | "project" | "repository";
  /** The names that fit, with commas between them. */
  is?: string;
}

export interface StartedWorkflow {
  name: string;
  description?: string;
  start: { type: TriggerKind | "schedule"; name: string; values: Record<string, unknown> };
  /** What the agent does. `<name.field>` stands for what the first block answers. */
  chat: { prompt: string; folders?: FolderChoice[]; base?: string; agent?: string };
}

/** The blocks and the line of a workflow that starts a Build chat when something happens. */
export function startedChat({ start, chat }: StartedWorkflow, newId: () => string) {
  const [first, second] = [newId(), newId()];
  return {
    blocks: {
      [first]: {
        id: first,
        type: start.type,
        name: start.name,
        position: { x: 80, y: 80 },
        values: start.values,
        enabled: true,
      },
      [second]: {
        id: second,
        type: "build_chat",
        name: "Build chat",
        position: { x: 426, y: 80 },
        values: {
          prompt: chat.prompt,
          folders: (chat.folders ?? []).map((rule) => ({ id: newId(), ...rule })),
          ...(chat.base ? { base: chat.base } : {}),
          ...(chat.agent ? { agent: chat.agent } : {}),
        },
        enabled: true,
      },
    },
    edges: [{ id: newId(), source: first, sourceHandle: "source", target: second }],
  };
}

type Host = string | null;

const ask = <T>(what: string, rest: Record<string, unknown> = {}, host?: Host): Promise<T> =>
  askBuild<T>("triggers", { ask: what, ...rest }, host);

export const listTriggers = (host?: Host) => ask<TriggerInfo[]>("triggers", {}, host);
export const triggerFolders = (host?: Host) => ask<OpenFolder[]>("folders", {}, host);
/** Only their names. The keys stay sealed on the computer that has them. */
export const triggerAccounts = (host?: Host) => ask<TriggerAccount[]>("accounts", {}, host);

/** Makes a workflow and turns it on. When it still needs something, it stays off and `why` says what. */
export const createTriggered = (made: StartedWorkflow, newId: () => string, host?: Host) =>
  ask<{ id: string; live: boolean; why: string | null }>(
    "create",
    {
      workflow: {
        id: newId(),
        name: made.name,
        description: made.description ?? "",
        folderId: null,
        ...startedChat(made, newId),
        variables: [],
        locked: false,
        createdAt: 0,
        updatedAt: 0,
      },
    },
    host,
  );

export const pauseTriggered = (id: string, paused: boolean, host?: Host) =>
  ask<null>("pause", { id, paused }, host);
export const runTriggered = (id: string, host?: Host) => ask<{ id: string }>("run", { id }, host);
/** Turns it off. The workflow and its versions stay. */
export const removeTriggered = (id: string, host?: Host) => ask<null>("remove", { id }, host);

export const missedStarts = (host?: Host) => ask<MissedStart[]>("missed", {}, host);
export const runMissed = (events: MissedKey[], host?: Host) =>
  ask<null>("missed.run", { events }, host);
export const dismissMissed = (events: MissedKey[], host?: Host) =>
  ask<null>("missed.dismiss", { events }, host);
export const restoreMissed = (events: MissedKey[], host?: Host) =>
  ask<null>("missed.restore", { events }, host);

export const replyDrafts = (host?: Host) => ask<ReplyDraft[]>("drafts", {}, host);
export const sendReplyDraft = (id: string, text: string, host?: Host) =>
  ask<null>("draft.send", { id, text }, host);
export const dropReplyDraft = (id: string, host?: Host) => ask<null>("draft.drop", { id }, host);
export const restoreReplyDraft = (id: string, host?: Host) =>
  ask<null>("draft.restore", { id }, host);

export const replyPlaces = (host?: Host) => ask<ReplyPlace[]>("places", {}, host);
export const setReplyPlace = (
  { account, place }: Pick<ReplyPlace, "account" | "place">,
  replies: boolean,
  host?: Host,
) => ask<null>("place.set", { account, place, replies }, host);

export const waitingRuns = (host?: Host) => ask<WaitingRun[]>("questions", {}, host);
export const answerRun = (run: string, key: string, answer: RunAnswer, host?: Host) =>
  ask<null>("answer", { run, key, answer }, host);
