import type { ServerRequest } from "@misty/core/request";
import { readSavedTurn, type ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import { isWakePrompt, wentOn } from "@misty/agent-kit/conversation/wentOn";
import { wireList, wireOf, wireText } from "@misty/core/wireFields";
import type { SharedTurn, SharedTurnState } from "./sharedWorkspaces";

/** Account event topic notifying only the owner and chosen viewers of a shared Build chat. */
export const sharedBuildChatTopic = "shared_build_chat";

/** Someone opened a shared chat or left it. */
export const sharedBuildChatHereTopic = "shared_build_chat_here";

/** How often someone who looks at a shared chat says that they still do. The server forgets them after 45 seconds. */
export const sharedHereEveryMs = 20_000;

interface SharedBuildChatViewer {
  user_id: string;
  name: string;
  username: string;
  avatar_version: number;
  /** The owner asked them to carry on with it in a copy of their own. */
  handed: boolean;
}

export type SharedBuildChatPerson = Pick<SharedBuildChatViewer, "user_id" | "name">;

export interface BuildChatShareState {
  session_id: string;
  shared: boolean;
  space_id?: string;
  space_name?: string;
  viewers: SharedBuildChatViewer[];
  updated_at?: string;
}

export interface SharedBuildChatSummary {
  session_id: string;
  space_id: string;
  space_name: string;
  owner_user_id: string;
  owner_name: string;
  owner_avatar_version: number;
  title: string;
  engine_id: string;
  status: string;
  updated_at: string;
  shared_at: string;
  /** Its owner asked this person to carry on with it in a copy of their own. */
  handed: boolean;
}

export interface SharedBuildChatTurn {
  id: string;
  state: string;
  turn?: ConversationTurn;
  change: number;
  started_at: string;
  updated_at: string;
}

interface SharedBuildChatTurnPage {
  chat: SharedBuildChatSummary;
  turns: SharedBuildChatTurn[];
  hasMore: boolean;
}

function hasForbiddenPrefix(value: string | null | undefined): boolean {
  const lower = (value ?? "").trim().toLowerCase();
  return (
    lower.startsWith("page:") ||
    lower.startsWith("bot:") ||
    lower.startsWith("helper:") ||
    lower.startsWith("bconv_") ||
    lower.startsWith("shared-turn-")
  );
}

/**
 * Only ordinary personal Build chats can be shared read-only.
 * Bot chats, helper/subagent chats, and page chats (Browser / Files) cannot be shared.
 */
export function canShareBuildChat(chat: {
  id?: string | null;
  workspaceId?: string | null;
  startedBy?: unknown;
  parentThreadId?: string | null;
  archived?: boolean;
}): boolean {
  if (chat.archived) return false;
  if (!chat.id?.trim()) return false;
  if (hasForbiddenPrefix(chat.id) || hasForbiddenPrefix(chat.workspaceId)) return false;
  if (chat.parentThreadId?.trim()) return false;
  if (chat.startedBy && typeof chat.startedBy === "object") {
    const rec = chat.startedBy as Record<string, unknown>;
    if (
      rec.bot_id ||
      rec.botId ||
      rec.conversation_id ||
      rec.conversationId ||
      rec.run_id ||
      rec.runId ||
      rec.kind === "helper" ||
      rec.kind === "subagent" ||
      rec.kind === "bot"
    ) {
      return false;
    }
  }
  return true;
}

const viewerOf = (value: unknown): SharedBuildChatViewer | null => {
  const raw = wireOf(value);
  const userId = wireText(raw.user_id);
  if (!userId) return null;
  const username = wireText(raw.username);
  const name = wireText(raw.name) || username || "Someone";
  return {
    user_id: userId,
    name,
    username: username || name,
    avatar_version: Number(raw.avatar_version) || 0,
    handed: Boolean(raw.handed_at),
  };
};

const shareStateOf = (value: unknown, fallbackSessionId = ""): BuildChatShareState => {
  const raw = wireOf(value);
  const viewers = wireList<unknown>(raw.viewers)
    .map(viewerOf)
    .filter((item): item is SharedBuildChatViewer => item !== null);
  const spaceId = wireText(raw.space_id) || undefined;
  const spaceName = wireText(raw.space_name) || undefined;
  const updatedAt = wireText(raw.updated_at) || undefined;
  return {
    session_id: wireText(raw.session_id) || fallbackSessionId,
    shared: raw.shared === true && viewers.length > 0,
    ...(spaceId ? { space_id: spaceId } : {}),
    ...(spaceName ? { space_name: spaceName } : {}),
    viewers,
    ...(updatedAt ? { updated_at: updatedAt } : {}),
  };
};

const summaryOf = (value: unknown): SharedBuildChatSummary => {
  const raw = wireOf(value);
  return {
    session_id: wireText(raw.session_id),
    space_id: wireText(raw.space_id),
    space_name: wireText(raw.space_name),
    owner_user_id: wireText(raw.owner_user_id),
    owner_name: wireText(raw.owner_name) || "Someone",
    owner_avatar_version: Number(raw.owner_avatar_version) || 0,
    title: wireText(raw.title) || "Build chat",
    engine_id: wireText(raw.engine_id) || "claude",
    status: wireText(raw.status) || "idle",
    updated_at: wireText(raw.updated_at),
    shared_at: wireText(raw.shared_at),
    handed: Boolean(raw.handed_at),
  };
};

const buildTurnOf = (value: unknown): SharedBuildChatTurn => {
  const raw = wireOf(value);
  return {
    id: wireText(raw.id),
    state: wireText(raw.state) || "completed",
    turn: (raw.document ? readSavedTurn(raw.document) : null) ?? undefined,
    change: Number(raw.change) || 0,
    started_at: wireText(raw.started_at),
    updated_at: wireText(raw.updated_at),
  };
};

const enc = encodeURIComponent;

const send = (method: string, body: unknown = {}) => ({ method, body: JSON.stringify(body) });

export function createSharedBuildChatsApi(request: ServerRequest) {
  return {
    /** Reads the owner's current share state for a Build chat. */
    getShare: async (sessionId: string): Promise<BuildChatShareState> =>
      shareStateOf(await request(`/me/build-chats/${enc(sessionId)}/share`), sessionId),

    /** Shares a Build chat with exactly these people of one Space. Nobody left ends the sharing at once. */
    setShare: async (
      sessionId: string,
      spaceId: string,
      viewerIds: readonly string[],
    ): Promise<BuildChatShareState> => {
      const at = `/me/build-chats/${enc(sessionId)}/share`;
      if (!viewerIds.length) {
        await request<void>(at, { method: "DELETE" });
        return { session_id: sessionId, shared: false, viewers: [] };
      }
      const body = { space_id: spaceId, viewer_user_ids: viewerIds };
      return shareStateOf(await request(at, send("PUT", body)), sessionId);
    },

    /** Asks someone it is shared with to carry on with it in a copy of their own, or takes that back. */
    handOver: async (
      sessionId: string,
      userId: string,
      on: boolean,
    ): Promise<BuildChatShareState> =>
      shareStateOf(
        await request(
          `/me/build-chats/${enc(sessionId)}/hand-over`,
          send("POST", { user_id: userId, on }),
        ),
        sessionId,
      ),

    /** Lists read-only Build chats currently shared with the signed-in user. */
    listSharedWithMe: async (spaceId?: string): Promise<SharedBuildChatSummary[]> => {
      const query = spaceId ? `?space_id=${enc(spaceId)}` : "";
      const answer = wireOf(await request(`/me/shared-build-chats${query}`));
      return wireList<unknown>(answer.chats)
        .map(summaryOf)
        .filter((item) => Boolean(item.session_id));
    },

    /** Reads strictly sanitized turns of a read-only Build chat shared with the viewer. */
    turns: async (
      sessionId: string,
      which: { before?: string; after?: number } = {},
    ): Promise<SharedBuildChatTurnPage> => {
      const params: string[] = [];
      if (which.before) params.push(`before=${enc(which.before)}`);
      if (which.after !== undefined) params.push(`after=${enc(String(which.after))}`);
      const query = params.length ? `?${params.join("&")}` : "";
      const answer = wireOf(
        await request(`/me/shared-build-chats/${enc(sessionId)}/turns${query}`),
      );
      return {
        chat: summaryOf(answer.chat),
        turns: wireList<unknown>(answer.turns)
          .map(buildTurnOf)
          .filter((item) => Boolean(item.id)),
        hasMore: answer.has_more === true,
      };
    },

    /** Who looks at the chat now, its owner included. */
    peopleHere: async (sessionId: string): Promise<SharedBuildChatPerson[]> => {
      const answer = wireOf(await request(`/me/shared-build-chats/${enc(sessionId)}/together`));
      return wireList<unknown>(answer.people)
        .map(wireOf)
        .filter((person) => person.here === true)
        .map((person) => ({
          user_id: wireText(person.user_id),
          name: wireText(person.name) || "Someone",
        }));
    },

    /** Tells the others whether this person looks at the chat. */
    here: (sessionId: string, here: boolean) =>
      request<void>(`/me/shared-build-chats/${enc(sessionId)}/here`, send("POST", { here })),
  };
}

const timeOf = (at: string | undefined) => Date.parse(at ?? "") || 0;

/** Merges incremental shared Build chat turns by ID, keeping the newest change revision. */
export function mergeSharedBuildTurns(
  known: readonly SharedBuildChatTurn[],
  fresh: readonly SharedBuildChatTurn[],
): SharedBuildChatTurn[] {
  const byId = new Map(known.map((item) => [item.id, item]));
  for (const item of fresh) {
    const old = byId.get(item.id);
    if (!old || item.change >= old.change) byId.set(item.id, item);
  }
  return [...byId.values()].sort(
    (a, b) => timeOf(a.started_at) - timeOf(b.started_at) || a.id.localeCompare(b.id),
  );
}

function mapBuildTurnState(state: string): SharedTurnState {
  switch (state) {
    case "running":
    case "needs_you":
      return "running";
    case "canceled":
      return "canceled";
    case "failed":
      return "failed";
    default:
      return "done";
  }
}

/** What someone wrote, or why the chat went on by itself. */
const promptOf = (prompt: string) => (isWakePrompt(prompt) ? wentOn(prompt).why : prompt);

/**
 * Adapts strictly sanitized shared Build chat turns into `SharedTurn[]` so viewers can reuse
 * Misty's shared transcript renderer and copy-to-my-agent dialogs without duplication.
 */
export function sharedBuildTurnsAsSharedTurns(
  chat: SharedBuildChatSummary,
  turns: readonly SharedBuildChatTurn[],
): SharedTurn[] {
  return turns.map((entry, index) => ({
    id: entry.id,
    chat_id: chat.session_id,
    user_id: chat.owner_user_id,
    device_id: "",
    engine_id: chat.engine_id || "claude",
    text: promptOf(entry.turn?.run.prompt ?? ""),
    state: mapBuildTurnState(entry.state),
    reason: "",
    position: index,
    turn: entry.turn,
    commit: "",
    change: entry.change,
    created_at: entry.started_at,
    started_at: entry.started_at,
    finished_at:
      entry.state === "running" || entry.state === "needs_you" ? undefined : entry.updated_at,
  }));
}

/** Concise viewer list label, e.g. "Ana", "Ana and Ben", or "Ana, Ben and 2 others". */
export function formatViewerNames(viewers: readonly { name: string }[]): string {
  const names = viewers.map((v) => v.name.trim()).filter(Boolean);
  if (names.length === 0) return "";
  if (names.length === 1) return names[0]!;
  if (names.length === 2) return `${names[0]} and ${names[1]}`;
  return `${names[0]}, ${names[1]} and ${names.length - 2} ${names.length - 2 === 1 ? "other" : "others"}`;
}
