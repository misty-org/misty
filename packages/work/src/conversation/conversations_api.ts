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

export interface ConversationStartedBy {
  bot_id?: string;
  conversation_id: string;
  run_id: string;
}

export interface ServerConversation {
  id: string;
  workspace_id: string;
  thread_id?: string;
  device_id: string;
  engine_id: string;
  title: string;
  status: string;
  active_run_id?: string;
  /** The conversation or Bot that started this chat's agent, when one did. */
  started_by?: ConversationStartedBy;
  revision: number;
  archived_at?: string;
  created_at: string;
  updated_at: string;
}

export type ConversationChange = Partial<
  Pick<
    ServerConversation,
    "workspace_id" | "thread_id" | "device_id" | "engine_id" | "title" | "status" | "started_by"
  >
> & { active_run_id?: string | null; archived?: boolean };

export interface ConversationTreeNode<T> {
  item: T;
  id: string;
  parentId?: string;
  depth: number;
  children: ConversationTreeNode<T>[];
}

/** Returns the parent conversation ID that started this conversation, if any. */
export function parentConversationIdOf(
  conversation: Pick<ServerConversation, "started_by"> | null | undefined,
): string | undefined {
  const id = conversation?.started_by?.conversation_id?.trim();
  return id || undefined;
}

/**
 * Organizes conversations or threads into a cycle-safe tree by who started whom.
 * When `resolveMissingParent` is supplied, items whose immediate parent is hidden or archived
 * attach to their nearest visible ancestor rather than disappearing.
 */
export function buildConversationTree<T>(
  items: readonly T[],
  getId: (item: T) => string,
  getParentId: (item: T) => string | undefined,
  resolveMissingParent?: (missingParentId: string) => string | undefined,
): ConversationTreeNode<T>[] {
  const orderedIds: string[] = [];
  const byId = new Map<string, T>();
  const rawParentById = new Map<string, string | undefined>();

  for (const item of items) {
    const id = getId(item)?.trim();
    if (!id || byId.has(id)) continue;
    byId.set(id, item);
    orderedIds.push(id);
    const parent = getParentId(item)?.trim();
    rawParentById.set(id, parent && parent !== id ? parent : undefined);
  }

  const effectiveParent = new Map<string, string | undefined>();
  const resolveVisibleParent = (id: string): string | undefined => {
    const seen = new Set<string>([id]);
    let cursor = rawParentById.get(id);
    while (cursor) {
      if (seen.has(cursor)) return undefined;
      seen.add(cursor);
      if (byId.has(cursor)) return cursor;
      cursor = resolveMissingParent?.(cursor)?.trim() || undefined;
    }
    return undefined;
  };

  for (const id of orderedIds) {
    effectiveParent.set(id, resolveVisibleParent(id));
  }

  // Break any remaining cycles among visible items deterministically.
  for (const id of orderedIds) {
    const seen = new Set<string>([id]);
    let cursor = effectiveParent.get(id);
    while (cursor) {
      if (seen.has(cursor)) {
        effectiveParent.set(id, undefined);
        break;
      }
      seen.add(cursor);
      cursor = effectiveParent.get(cursor);
    }
  }

  const childrenByParent = new Map<string, string[]>();
  const rootIds: string[] = [];
  for (const id of orderedIds) {
    const parent = effectiveParent.get(id);
    if (parent) {
      const list = childrenByParent.get(parent) ?? [];
      list.push(id);
      childrenByParent.set(parent, list);
    } else {
      rootIds.push(id);
    }
  }

  const built = new Set<string>();
  const buildNode = (id: string, depth: number): ConversationTreeNode<T> | null => {
    if (built.has(id)) return null;
    const item = byId.get(id);
    if (!item) return null;
    built.add(id);
    const childIds = childrenByParent.get(id) ?? [];
    const children: ConversationTreeNode<T>[] = [];
    for (const childId of childIds) {
      const child = buildNode(childId, depth + 1);
      if (child) children.push(child);
    }
    return {
      item,
      id,
      parentId: effectiveParent.get(id),
      depth,
      children,
    };
  };

  const roots: ConversationTreeNode<T>[] = [];
  for (const id of rootIds) {
    const node = buildNode(id, 0);
    if (node) roots.push(node);
  }
  // Safety net: any unbuilt node (should not occur after cycle breaking) becomes a root.
  for (const id of orderedIds) {
    if (!built.has(id)) {
      const node = buildNode(id, 0);
      if (node) roots.push(node);
    }
  }
  return roots;
}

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
  ...(row.started_by ? { started_by: row.started_by } : {}),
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
