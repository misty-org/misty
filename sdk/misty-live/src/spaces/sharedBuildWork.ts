import { askBuild } from "@misty/agent-kit/build/buildRequests";
import type { ServerRequest } from "../conversation/conversationsApi";
import { isWakePrompt, wentOn } from "../conversation/wentOn";
import { wireList, wireOf, wireText } from "@misty/core/wireFields";
import type { SharedBuildChatLevel } from "./sharedBuildChats";
import type { SharedTurn } from "./sharedWorkspaces";

/** Someone came, left, is typing, or did something in a shared chat. */
export const sharedBuildChatHereTopic = "shared_build_chat_here";

/** How often someone who looks at a shared chat says that they still do. The server forgets them after 45 seconds. */
export const sharedHereEveryMs = 20_000;

/** Shown before the owner lets anyone work in a chat. */
export const workingTogetherWarning = [
  "Their messages use your agent account and count toward your limits.",
  "They can send and queue messages, steer and stop the agent, and approve commands inside the chat’s own computer.",
  "Pushes, merges, secrets, new network addresses and files outside that computer still ask only you.",
] as const;

export interface SharedBuildPerson {
  user_id: string;
  name: string;
  avatar_version: number;
  level: "owner" | SharedBuildChatLevel;
  here: boolean;
  typing: boolean;
}

export type SharedBuildActionKind = "message" | "steer" | "stop" | "answer" | "unqueue";

export interface SharedBuildAction {
  id: string;
  user_id: string;
  name: string;
  kind: SharedBuildActionKind;
  /** What was written. Empty for the other kinds. */
  text: string;
  /** Only for an answer. */
  allows: boolean;
  /** `waiting` for the owner's computer, `taken` by it, `done` or `refused`. */
  state: "waiting" | "taken" | "done" | "refused";
  reason: string;
  turn_id: string;
  created_at: string;
}

/** A command inside the chat's own computer that waits for a yes. */
export interface SharedBuildQuestion {
  id: string;
  summary: string;
  details: string;
}

export interface SharedBuildPreview {
  id: string;
  label: string;
  state: string;
}

export interface SharedBuildTogether {
  session_id: string;
  space_id: string;
  owner_user_id: string;
  level: SharedBuildPerson["level"];
  in_machine: boolean;
  people: SharedBuildPerson[];
  actions: SharedBuildAction[];
  questions: SharedBuildQuestion[];
  previews: SharedBuildPreview[];
}

const levelOf = (value: unknown): SharedBuildPerson["level"] =>
  value === "owner" || value === "work" ? value : "read";

const kinds: readonly string[] = ["message", "steer", "stop", "answer", "unqueue"];

function actionOf(value: unknown): SharedBuildAction | null {
  const raw = wireOf(value);
  const kind = wireText(raw.kind);
  if (!wireText(raw.id) || !kinds.includes(kind)) return null;
  const body = wireOf(raw.body);
  const state = wireText(raw.state);
  return {
    id: wireText(raw.id),
    user_id: wireText(raw.user_id),
    name: wireText(raw.name) || "Someone",
    kind: kind as SharedBuildActionKind,
    text: wireText(body.text),
    allows: wireText(wireOf(body.answer).decision) === "allow",
    state: state === "taken" || state === "done" || state === "refused" ? state : "waiting",
    reason: wireText(raw.reason),
    turn_id: wireText(raw.turn_id),
    created_at: wireText(raw.created_at),
  };
}

function togetherOf(value: unknown): SharedBuildTogether {
  const raw = wireOf(value);
  const live = wireOf(raw.live);
  return {
    session_id: wireText(raw.session_id),
    space_id: wireText(raw.space_id),
    owner_user_id: wireText(raw.owner_user_id),
    level: levelOf(raw.level),
    in_machine: raw.in_machine === true,
    people: wireList<unknown>(raw.people).map((item) => {
      const person = wireOf(item);
      return {
        user_id: wireText(person.user_id),
        name: wireText(person.name) || wireText(person.username) || "Someone",
        avatar_version: Number(person.avatar_version) || 0,
        level: levelOf(person.level),
        here: person.here === true,
        typing: person.typing === true,
      };
    }),
    actions: wireList<unknown>(raw.actions)
      .map(actionOf)
      .filter((item): item is SharedBuildAction => item !== null),
    questions: wireList<unknown>(live.questions).map((item) => {
      const question = wireOf(item);
      return {
        id: wireText(question.id),
        summary: wireText(question.summary),
        details: wireText(question.details),
      };
    }),
    previews: wireList<unknown>(live.previews).map((item) => {
      const preview = wireOf(item);
      return {
        id: wireText(preview.id),
        label: wireText(preview.label) || "App",
        state: wireText(preview.state),
      };
    }),
  };
}

const post = (body: unknown) => ({ method: "POST", body: JSON.stringify(body) });

export type SharedBuildDoes =
  | { kind: "message" | "steer"; text: string }
  | { kind: "stop" }
  | { kind: "answer"; question: string; allows: boolean }
  | { kind: "unqueue"; action: string };

const bodyOf = (does: SharedBuildDoes) => {
  switch (does.kind) {
    case "message":
    case "steer":
      return { text: does.text };
    case "answer":
      return { answer: { decision: does.allows ? "allow" : "deny" } };
    case "unqueue":
      return { action_id: does.action };
    default:
      return {};
  }
};

export function createSharedBuildWorkApi(request: ServerRequest) {
  const at = (sessionId: string, end: string) =>
    `/me/shared-build-chats/${encodeURIComponent(sessionId)}/${end}`;
  return {
    together: async (sessionId: string): Promise<SharedBuildTogether> =>
      togetherOf(await request(at(sessionId, "together"))),
    here: (sessionId: string, here: boolean, typing: boolean) =>
      request<void>(at(sessionId, "here"), post({ here, typing })),
    /** `id` is made once for one press, so sending it again does nothing twice. */
    act: async (
      sessionId: string,
      id: string,
      does: SharedBuildDoes,
    ): Promise<SharedBuildAction | null> =>
      actionOf(
        await request(
          at(sessionId, "actions"),
          post({
            id,
            kind: does.kind,
            ...(does.kind === "answer" ? { request_id: does.question } : {}),
            body: bodyOf(does),
          }),
        ),
      ),
  };
}

/** An address of this computer that leads to the app in someone else's chat, for this person only. */
export const openSharedPreview = (conversation: string, preview: string) =>
  askBuild<{ url: string }>("sharing", { ask: "open_preview", conversation, preview_id: preview });

/** What waits in line, oldest first. */
export const waitingMessages = (
  together: SharedBuildTogether | undefined,
  working: ReadonlySet<string>,
) =>
  (together?.actions ?? []).filter(
    (action) =>
      (action.kind === "message" || action.kind === "steer") &&
      (action.state === "waiting" || (action.state === "taken" && !working.has(action.turn_id))),
  );

/** What someone did, in words, for the list of what happened. */
export function saidOf(action: SharedBuildAction): string {
  const did = {
    message: "sent a message",
    steer: "steered the agent",
    stop: "stopped the agent",
    answer: action.allows ? "approved a command" : "refused a command",
    unqueue: "took a message back",
  }[action.kind];
  return action.state === "refused" && action.reason ? `${did}. ${action.reason}` : did;
}

/** Shows a turn that someone else's message started under their name, with their words. */
export function withSenders(
  turns: readonly SharedTurn[],
  actions: readonly SharedBuildAction[],
): SharedTurn[] {
  const sent = new Map(actions.filter((item) => item.turn_id).map((item) => [item.turn_id, item]));
  return turns.map((turn) => {
    if (!isWakePrompt(turn.text)) return turn;
    const action = sent.get(turn.turn?.run.id ?? turn.id) ?? sent.get(turn.id);
    return action
      ? { ...turn, user_id: action.user_id, text: action.text }
      : { ...turn, text: wentOn(turn.text).why };
  });
}
