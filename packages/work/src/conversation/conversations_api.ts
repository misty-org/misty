import { readSavedTurn, type ConversationTurn } from "./saved_turns";

/** Sends one request to the owner's Misty server. It throws an error with a `status` when the server refuses. */
export type ServerRequest = <T>(
  path: string,
  init?: {
    method?: string;
    headers?: Record<string, string>;
    body?: string | Uint8Array<ArrayBuffer>;
  },
) => Promise<T>;

export interface ServerConversation {
  id: string;
  workspace_id: string;
  thread_id?: string;
  device_id: string;
  engine_id: string;
  title: string;
  status: string;
  active_run_id?: string;
  /** The Bot that started this chat's agent, when one did. */
  started_by?: { bot_id: string; conversation_id: string; run_id: string };
  revision: number;
  archived_at?: string;
  created_at: string;
  updated_at: string;
}

export type ConversationChange = Partial<
  Pick<
    ServerConversation,
    "workspace_id" | "thread_id" | "device_id" | "engine_id" | "title" | "status"
  >
> & { active_run_id?: string | null; archived?: boolean };

export interface ServerTurn {
  id: string;
  state: string;
  document: unknown;
  change: number;
}

export interface TurnsPage {
  turns: ConversationTurn[];
  /** The last write in this page. Ask for what came after it to catch up. */
  change: number;
  hasMore: boolean;
}

export const conversationTopic = "conversation";

export const errorStatus = (error: unknown): number | undefined => {
  const status = (error as { status?: unknown } | null)?.status;
  return typeof status === "number" ? status : undefined;
};

const sessions = "/me/agent-sessions";
const turnsPath = (id: string) => `${sessions}/${encodeURIComponent(id)}/turns`;

const put = (body: unknown) => ({ method: "PUT", body: JSON.stringify(body) });

export async function listConversations(request: ServerRequest): Promise<ServerConversation[]> {
  return (await request<{ sessions?: ServerConversation[] }>(sessions)).sessions ?? [];
}

const saved = (id: string, change: ConversationChange, revision: number) =>
  put({ id, ...change, expected_revision: revision });

const changeOf = (row: ServerConversation): ConversationChange => ({
  workspace_id: row.workspace_id,
  thread_id: row.thread_id,
  device_id: row.device_id,
  engine_id: row.engine_id,
  title: row.title,
  status: row.status,
  active_run_id: row.active_run_id,
});

/** Changes a conversation the server knows, and only the fields given. Answers null when it isn't there. */
export async function changeConversation(
  request: ServerRequest,
  id: string,
  change: ConversationChange,
): Promise<ServerConversation | null> {
  for (let attempt = 0; ; attempt++) {
    const row = (await listConversations(request)).find((item) => item.id === id);
    if (!row) return null;
    try {
      return await request(sessions, saved(id, { ...changeOf(row), ...change }, row.revision));
    } catch (error) {
      if (errorStatus(error) !== 409 || attempt === 2) throw error;
    }
  }
}

/**
 * Saves a conversation from the computer that runs it. A title changed on another device wins over this one.
 * Answers null when the conversation was deleted on another device.
 */
export async function saveConversation(
  request: ServerRequest,
  id: string,
  change: ConversationChange,
  revision: number,
): Promise<ServerConversation | null> {
  try {
    return await request<ServerConversation>(sessions, saved(id, change, revision));
  } catch (error) {
    const status = errorStatus(error);
    if (status === 404 && revision > 0) return null;
    if (status !== 409) throw error;
    const title = (await listConversations(request)).find((item) => item.id === id)?.title;
    return changeConversation(request, id, { ...change, title: title ?? change.title });
  }
}

export async function deleteConversation(request: ServerRequest, id: string): Promise<void> {
  await request(`${sessions}/${encodeURIComponent(id)}`, { method: "DELETE" }).catch((error) => {
    if (errorStatus(error) !== 404) throw error;
  });
}

async function readTurns(request: ServerRequest, path: string): Promise<TurnsPage> {
  const page = await request<{ turns?: ServerTurn[]; has_more?: boolean }>(path);
  const rows = page.turns ?? [];
  return {
    turns: rows.flatMap((row) => readSavedTurn(row.document) ?? []),
    change: Math.max(0, ...rows.map((row) => row.change)),
    hasMore: Boolean(page.has_more),
  };
}

/** The newest turns, or the ones before a turn, oldest first. */
export const listTurns = (request: ServerRequest, id: string, before?: string) =>
  readTurns(request, `${turnsPath(id)}${before ? `?before=${encodeURIComponent(before)}` : ""}`);

/** Every turn written since `change`. */
export async function turnsSince(
  request: ServerRequest,
  id: string,
  change: number,
): Promise<TurnsPage> {
  const turns: ConversationTurn[] = [];
  let last = change;
  for (;;) {
    const page = await readTurns(request, `${turnsPath(id)}?after=${last}`);
    turns.push(...page.turns);
    last = Math.max(last, page.change);
    if (!page.hasMore) return { turns, change: last, hasMore: false };
  }
}

/** Sends turns from the computer that ran them. Each document is the JSON text of a ConversationTurn. */
export const putTurns = (
  request: ServerRequest,
  id: string,
  turns: readonly { id: string; state: string; startedAt: number; document: string }[],
): Promise<unknown> =>
  request(turnsPath(id), {
    method: "PUT",
    body: `{"turns":[${turns
      .map(
        (turn) =>
          `{"id":${JSON.stringify(turn.id)},"state":${JSON.stringify(turn.state)},"started_at":${JSON.stringify(
            new Date(turn.startedAt).toISOString(),
          )},"document":${turn.document}}`,
      )
      .join(",")}]}`,
  });
