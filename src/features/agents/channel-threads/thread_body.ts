import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import type { ThreadFolderStayed } from "./thread_folder";
import type { PersonBody, StoredTurnMessage } from "./thread_types";

const encoder = new TextEncoder();

export function decodeBody<T>(body: unknown): T | null {
  if (!body || typeof body !== "object" || Array.isArray(body)) return null;
  return body as T;
}

export function byteSize(value: unknown): number {
  return encoder.encode(JSON.stringify(value)).length;
}

export function personBody(text: string, previous?: unknown): PersonBody {
  const coreTask = decodeBody<PersonBody>(previous)?.coreTask;
  return { v: 1, text, ...(coreTask ? { coreTask } : {}) };
}

// Adapted from T3 Code composerSubmission.ts (3230a8a3, MIT). The shared
// API applies db.MaxAgentMessageBytes to raw JSON, including escaped text.
const maxAgentMessageBytes = 64 * 1024;

export function threadPromptLengthError(text: string, previous?: unknown) {
  // Even a lone surrogate takes at most six bytes after JSON escaping.
  if (!previous && text.length * 6 + 32 <= maxAgentMessageBytes) return;
  const excess = byteSize(personBody(text, previous)) - maxAgentMessageBytes;
  if (excess <= 0) return;
  return `Prompt is ${excess.toLocaleString()} ${excess === 1 ? "byte" : "bytes"} over the 64 KiB limit. Shorten or split it before sending.`;
}

function shrinkValue(value: unknown, most: number): unknown {
  if (typeof value === "string") return value.length > most ? value.slice(0, most) : value;
  if (Array.isArray(value)) return value.map((item) => shrinkValue(item, most));
  if (value && typeof value === "object")
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>).map(([key, item]) => [
        key,
        shrinkValue(item, most),
      ]),
    );
  return value;
}

export function shrinkToFit<T>(value: T, budget: number): T | null {
  if (byteSize(value) <= budget) return value;
  for (const most of [32_000, 8_000, 2_000, 500, 120]) {
    const shrunk = shrinkValue(value, most) as T;
    if (byteSize(shrunk) <= budget) return shrunk;
  }
  return null;
}

export const newNonce = (prefix: string) => `${prefix}_${crypto.randomUUID()}`;

export const threadTitle = (title: string) => title.trim().slice(0, 200);

export function stayedList(stayed: readonly ThreadFolderStayed[]): string {
  const names = stayed.map((item) => item.path);
  if (names.length <= 3) return names.join(", ");
  return `${names.slice(0, 3).join(", ")} and ${names.length - 3} more`;
}

export function storedMessage(message: GlobalAiMessage): StoredTurnMessage {
  const {
    id: _id,
    appRequest: _appRequest,
    screenRequest: _screenRequest,
    folderGrants: _folderGrants,
    artifact: _artifact,
    author: _author,
    runBy: _runBy,
    stoppedBy: _stoppedBy,
    ...kept
  } = message;
  return kept;
}
