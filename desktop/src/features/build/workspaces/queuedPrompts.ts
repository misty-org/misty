import type { OpenPage } from "@misty/agent-kit/runs/openPage";
import type { EngineRunFile } from "@features/agents";
import { createDeviceSetting } from "@shared/lib/deviceSetting";
import { sanitizePersistedSettings, type QueuedTurnSettings } from "./queuedPromptSettings";

// Messages that wait for their turn, and how this window keeps them over a reload.

export type QueuedDeliveryState = "queued" | "next" | "steering" | "sending" | "after_turn";

/** A file of a waiting message. This computer's queue keeps what is in it, so only its name may be here. */
export type QueuedFile = Omit<EngineRunFile, "dataUrl"> & { dataUrl?: string };

export interface PersonalQueuedPrompt {
  id: string;
  text: string;
  /** Its place in this computer's queue, which keeps it. Without one it waits in this window. */
  position?: number;
  files?: QueuedFile[];
  /** Where the person was when they wrote it. */
  page?: OpenPage;
  ownerUserId: string;
  createdAt: number;
  /** Current delivery lifecycle state for this queued item. */
  deliveryState?: QueuedDeliveryState;
  /** Desired settings snapshot captured when this message was queued. */
  settings?: QueuedTurnSettings;
  /** Optional non-fatal note when steering falls back to after-turn delivery. */
  statusNote?: string;
}

const QUEUE_STORAGE_SCOPE = "workspace-prompt-queues.v1";
const MAX_PERSISTED_CONVERSATIONS = 50;
const MAX_PERSISTED_ITEMS_PER_CONV = 20;
const MAX_PERSISTED_FILE_DATA_URL_CHARS = 512 * 1024;
const MAX_PERSISTED_TOTAL_CHARS = 2 * 1024 * 1024;

type PersistedQueuedPrompt = Omit<PersonalQueuedPrompt, "page">;
type PersistedQueueMap = Record<string, PersistedQueuedPrompt[]>;

function normalizeDeliveryStateForRestore(value: unknown): QueuedDeliveryState {
  // Transient in-flight states cannot survive a reload; restore them cleanly to queued.
  if (value === "after_turn") return "after_turn";
  return "queued";
}

function sanitizePersistedFiles(raw: unknown): EngineRunFile[] | undefined {
  if (!Array.isArray(raw) || raw.length === 0) return undefined;
  const files: EngineRunFile[] = [];
  for (const entry of raw.slice(0, 8)) {
    if (!entry || typeof entry !== "object") continue;
    const record = entry as Record<string, unknown>;
    const name = typeof record.name === "string" ? record.name.trim().slice(0, 260) : "";
    const mimeType =
      typeof record.mimeType === "string" ? record.mimeType.trim().slice(0, 120) : "";
    if (!name) continue;
    const rawDataUrl = typeof record.dataUrl === "string" ? record.dataUrl : "";
    const dataUrl =
      rawDataUrl.startsWith("data:") && rawDataUrl.length <= MAX_PERSISTED_FILE_DATA_URL_CHARS
        ? rawDataUrl
        : "";
    files.push({ name, mimeType: mimeType || "application/octet-stream", dataUrl });
  }
  return files.length ? files : undefined;
}

function normalizePersistedItem(raw: unknown): PersistedQueuedPrompt | null {
  if (!raw || typeof raw !== "object") return null;
  const record = raw as Record<string, unknown>;
  const id = typeof record.id === "string" ? record.id.trim() : "";
  const text = typeof record.text === "string" ? record.text.trim() : "";
  const ownerUserId = typeof record.ownerUserId === "string" ? record.ownerUserId.trim() : "";
  if (!id || !text || !ownerUserId) return null;
  const createdAt =
    typeof record.createdAt === "number" && Number.isFinite(record.createdAt)
      ? record.createdAt
      : Date.now();
  const files = sanitizePersistedFiles(record.files);
  const settings = sanitizePersistedSettings(record.settings);
  const statusNote =
    typeof record.statusNote === "string" && record.statusNote.trim()
      ? record.statusNote.trim().slice(0, 300)
      : undefined;
  return {
    id,
    text,
    ownerUserId,
    createdAt,
    deliveryState: normalizeDeliveryStateForRestore(record.deliveryState),
    ...(files ? { files } : {}),
    ...(settings ? { settings } : {}),
    ...(statusNote ? { statusNote } : {}),
  };
}

function normalizePersistedQueues(stored: unknown): PersistedQueueMap {
  if (!stored || typeof stored !== "object") return {};
  const result: PersistedQueueMap = {};
  const entries = Object.entries(stored as Record<string, unknown>);
  for (const [convId, list] of entries) {
    if (!convId || !Array.isArray(list)) continue;
    const normalized = list
      .slice(0, MAX_PERSISTED_ITEMS_PER_CONV)
      .map(normalizePersistedItem)
      .filter((item): item is PersistedQueuedPrompt => item !== null);
    if (normalized.length) result[convId] = normalized;
  }
  return prunePersistedQueues(result);
}

export function toPersistedItem(item: PersonalQueuedPrompt): PersistedQueuedPrompt {
  // Never persist transient OpenPage reference text across reloads.
  const files = item.files?.length
    ? item.files.map((file) => ({
        name: file.name,
        mimeType: file.mimeType,
        dataUrl:
          file.dataUrl && file.dataUrl.length <= MAX_PERSISTED_FILE_DATA_URL_CHARS
            ? file.dataUrl
            : "",
      }))
    : undefined;
  return {
    id: item.id,
    text: item.text,
    ownerUserId: item.ownerUserId,
    createdAt: item.createdAt,
    deliveryState: normalizeDeliveryStateForRestore(item.deliveryState),
    ...(files ? { files } : {}),
    ...(item.settings ? { settings: item.settings } : {}),
    ...(item.statusNote ? { statusNote: item.statusNote } : {}),
  };
}

export function prunePersistedQueues(map: PersistedQueueMap): PersistedQueueMap {
  const ranked = Object.entries(map)
    .filter(([, items]) => items.length > 0)
    .map(([convId, items]) => ({
      convId,
      items: items.slice(0, MAX_PERSISTED_ITEMS_PER_CONV),
      latest: Math.max(...items.map((item) => item.createdAt)),
    }))
    .sort((a, b) => b.latest - a.latest)
    .slice(0, MAX_PERSISTED_CONVERSATIONS);

  const out: PersistedQueueMap = {};
  let totalChars = 2;
  for (const entry of ranked) {
    let items = entry.items;
    let serialized = JSON.stringify(items);
    if (totalChars + serialized.length + entry.convId.length + 6 > MAX_PERSISTED_TOTAL_CHARS) {
      // Drop inline attachment payloads first so queued message text survives reloads.
      items = items.map((item) =>
        item.files?.length
          ? { ...item, files: item.files.map((f) => ({ ...f, dataUrl: "" })) }
          : item,
      );
      serialized = JSON.stringify(items);
    }
    if (totalChars + serialized.length + entry.convId.length + 6 > MAX_PERSISTED_TOTAL_CHARS) {
      continue;
    }
    out[entry.convId] = items;
    totalChars += serialized.length + entry.convId.length + 6;
  }
  return out;
}

export const savedQueues = createDeviceSetting<PersistedQueueMap>({
  scope: QUEUE_STORAGE_SCOPE,
  defaults: {},
  normalize: normalizePersistedQueues,
});

/** This computer's queue keeps it, so the window doesn't. */
export const keptByHost = (item: PersonalQueuedPrompt) => item.position !== undefined;

export function persistConversationQueue(
  conversationId: string,
  queue: readonly PersonalQueuedPrompt[],
) {
  const persisted = queue.filter((item) => !keptByHost(item)).map(toPersistedItem);
  savedQueues.getState().set((current) => {
    const next = { ...current };
    if (persisted.length) next[conversationId] = persisted;
    else delete next[conversationId];
    return prunePersistedQueues(next);
  });
}
