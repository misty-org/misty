import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { getThreadFamily, worktreeForThread } from "./thread_orchestration";
import type { AgentThreadMessageRow, AgentThreadRow } from "./thread_types";

export interface TurnCheckpoint {
  turnId: string;
  ref: string;
  createdAt: number;
}

export interface IndexedTranscriptSnippet {
  messageId: string;
  seq: number;
  text: string;
}

export interface IndexedTranscriptEntry {
  threadId: string;
  title: string;
  updatedAt: number;
  snippets: IndexedTranscriptSnippet[];
}

export interface TranscriptSearchHit {
  threadId: string;
  title: string;
  messageId: string;
  seq: number;
  excerpt: string;
  source: "indexed" | "fetched";
}

export interface ThreadMetadataSummary {
  id: string;
  title: string;
  worktreePath?: string;
  parentId: string | null;
  updatedAt: string;
}

type CheckpointMap = Record<string, TurnCheckpoint[]>;
type TranscriptIndexMap = Record<string, IndexedTranscriptEntry>;

const MAX_INDEXED_THREADS = 200;
const MAX_SNIPPETS_PER_THREAD = 40;
const MAX_SNIPPET_CHARS = 240;

function normalizeCheckpoints(raw: unknown): CheckpointMap | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const out: CheckpointMap = {};
  for (const [threadId, list] of Object.entries(raw as Record<string, unknown>)) {
    if (!threadId || !Array.isArray(list)) continue;
    const valid: TurnCheckpoint[] = [];
    for (const item of list) {
      if (!item || typeof item !== "object") continue;
      const c = item as Partial<TurnCheckpoint>;
      if (typeof c.turnId === "string" && c.turnId && typeof c.ref === "string" && c.ref) {
        valid.push({
          turnId: c.turnId,
          ref: c.ref,
          createdAt:
            typeof c.createdAt === "number" && Number.isFinite(c.createdAt) ? c.createdAt : 0,
        });
      }
    }
    if (valid.length) out[threadId] = valid;
  }
  return out;
}

function normalizeTranscriptIndex(raw: unknown): TranscriptIndexMap | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const out: TranscriptIndexMap = {};
  for (const [threadId, value] of Object.entries(raw as Record<string, unknown>)) {
    if (!threadId || !value || typeof value !== "object") continue;
    const entry = value as Partial<IndexedTranscriptEntry>;
    if (typeof entry.title !== "string" || !Array.isArray(entry.snippets)) continue;
    const snippets: IndexedTranscriptSnippet[] = [];
    for (const s of entry.snippets.slice(0, MAX_SNIPPETS_PER_THREAD)) {
      if (
        s &&
        typeof s === "object" &&
        typeof s.messageId === "string" &&
        typeof s.seq === "number" &&
        typeof s.text === "string"
      ) {
        snippets.push({
          messageId: s.messageId,
          seq: s.seq,
          text: s.text.slice(0, MAX_SNIPPET_CHARS),
        });
      }
    }
    out[threadId] = {
      threadId,
      title: entry.title,
      updatedAt:
        typeof entry.updatedAt === "number" && Number.isFinite(entry.updatedAt)
          ? entry.updatedAt
          : 0,
      snippets,
    };
  }
  return out;
}

const checkpointStorage = createDeviceSettingMap<CheckpointMap>({
  scope: "shell.thread-checkpoints.v1",
  normalize: normalizeCheckpoints,
});

const transcriptIndexStorage = createDeviceSettingMap<TranscriptIndexMap>({
  scope: "shell.transcript-index.v1",
  normalize: normalizeTranscriptIndex,
});

export function recordTurnCheckpoint(
  scope: string,
  threadId: string,
  turnId: string,
  ref: string,
): void {
  if (!threadId || !turnId || !ref.trim()) return;
  checkpointStorage.set(scope, (prev) => {
    const existing = prev?.[threadId] ?? [];
    const filtered = existing.filter((item) => item.turnId !== turnId);
    return {
      ...(prev ?? {}),
      [threadId]: [...filtered, { turnId, ref: ref.trim(), createdAt: Date.now() }],
    };
  });
}

export function listTurnCheckpoints(scope: string, threadId: string): TurnCheckpoint[] {
  return checkpointStorage.get(scope)?.[threadId] ?? [];
}

export async function getTurnDiff<TDiff>(input: {
  scope: string;
  threadId: string;
  fromTurnId: string;
  toTurnId: string;
  readDiff: (fromRef: string, toRef: string) => Promise<TDiff>;
}): Promise<TDiff | null> {
  const list = listTurnCheckpoints(input.scope, input.threadId);
  const from = list.find((c) => c.turnId === input.fromTurnId);
  const to = list.find((c) => c.turnId === input.toTurnId);
  if (!from || !to) return null;
  return input.readDiff(from.ref, to.ref);
}

export async function getFullThreadDiff<TDiff>(input: {
  scope: string;
  threadId: string;
  readDiff: (fromRef: string, toRef: string) => Promise<TDiff>;
}): Promise<TDiff | null> {
  const list = listTurnCheckpoints(input.scope, input.threadId);
  if (list.length < 2) return null;
  return input.readDiff(list[0]!.ref, list[list.length - 1]!.ref);
}

function extractMessageText(message: Pick<AgentThreadMessageRow, "body">): string {
  const body = message.body;
  if (typeof body === "string") return body.trim();
  if (body && typeof body === "object") {
    const record = body as Record<string, unknown>;
    if (typeof record.text === "string") return record.text.trim();
    if (typeof record.content === "string") return record.content.trim();
    if (typeof record.prompt === "string") return record.prompt.trim();
  }
  return "";
}

export function indexSettledMessages(
  scope: string,
  threadId: string,
  title: string,
  messages: readonly Pick<AgentThreadMessageRow, "id" | "seq" | "body">[],
): void {
  if (!threadId) return;
  const snippets: IndexedTranscriptSnippet[] = [];
  for (const msg of messages.slice(-MAX_SNIPPETS_PER_THREAD)) {
    const text = extractMessageText(msg);
    if (!text) continue;
    snippets.push({
      messageId: msg.id,
      seq: msg.seq,
      text: text.slice(0, MAX_SNIPPET_CHARS),
    });
  }
  transcriptIndexStorage.set(scope, (prev) => {
    const next: TranscriptIndexMap = {
      ...(prev ?? {}),
      [threadId]: {
        threadId,
        title: title || "Thread",
        updatedAt: Date.now(),
        snippets,
      },
    };
    const keys = Object.keys(next);
    if (keys.length > MAX_INDEXED_THREADS) {
      keys
        .sort((a, b) => (next[a]?.updatedAt ?? 0) - (next[b]?.updatedAt ?? 0))
        .slice(0, keys.length - MAX_INDEXED_THREADS)
        .forEach((k) => {
          delete next[k];
        });
    }
    return next;
  });
}

export function searchIndexedTranscripts(
  scope: string,
  query: string,
  limit = 50,
): TranscriptSearchHit[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [];
  const entries = Object.values(transcriptIndexStorage.get(scope) ?? {}).sort(
    (a, b) => b.updatedAt - a.updatedAt,
  );
  const hits: TranscriptSearchHit[] = [];
  for (const entry of entries) {
    for (const snippet of entry.snippets) {
      if (
        snippet.text.toLowerCase().includes(needle) ||
        entry.title.toLowerCase().includes(needle)
      ) {
        hits.push({
          threadId: entry.threadId,
          title: entry.title,
          messageId: snippet.messageId,
          seq: snippet.seq,
          excerpt: snippet.text,
          source: "indexed",
        });
        if (hits.length >= limit) return hits;
      }
    }
  }
  return hits;
}

export async function* searchThreadStream(input: {
  scope: string;
  query: string;
  threads: readonly Pick<AgentThreadRow, "id" | "title">[];
  fetchMessages: (
    threadId: string,
    signal?: AbortSignal,
  ) => Promise<readonly Pick<AgentThreadMessageRow, "id" | "seq" | "body">[]>;
  signal?: AbortSignal;
}): AsyncGenerator<TranscriptSearchHit> {
  const needle = input.query.trim().toLowerCase();
  if (!needle) return;
  const seen = new Set<string>();

  for (const hit of searchIndexedTranscripts(input.scope, needle)) {
    if (input.signal?.aborted) return;
    seen.add(`${hit.threadId}:${hit.messageId}`);
    yield hit;
  }

  for (const thread of input.threads) {
    if (input.signal?.aborted) return;
    const messages = await input.fetchMessages(thread.id, input.signal);
    if (input.signal?.aborted) return;
    const title = thread.title || "Thread";
    indexSettledMessages(input.scope, thread.id, title, messages);
    for (const msg of messages) {
      const key = `${thread.id}:${msg.id}`;
      if (seen.has(key)) continue;
      const text = extractMessageText(msg);
      if (text.toLowerCase().includes(needle)) {
        seen.add(key);
        yield {
          threadId: thread.id,
          title,
          messageId: msg.id,
          seq: msg.seq,
          excerpt: text.slice(0, MAX_SNIPPET_CHARS),
          source: "fetched",
        };
      }
    }
  }
}

export function batchThreadMetadata(
  scope: string,
  threadIds: readonly string[],
  loadedById: ReadonlyMap<string, Pick<AgentThreadRow, "id" | "title" | "updated_at">>,
): ThreadMetadataSummary[] {
  const unique = [...new Set(threadIds.filter(Boolean))];
  return unique.map((id) => {
    const loaded = loadedById.get(id);
    const worktree = worktreeForThread(scope, id);
    const family = getThreadFamily(scope, id);
    return {
      id,
      title: loaded?.title || worktree?.title || "Thread",
      ...(worktree ? { worktreePath: worktree.worktreePath } : {}),
      parentId: family.parentId,
      updatedAt: loaded?.updated_at ?? "",
    };
  });
}
