// Only assistant text from the authenticated child is eligible. Never include tool inputs or raw
// PTY data.
import { LocalToolRejected } from "@features/agents/tools/host";
import type { Command } from "./contract";
import type { Dispatch, Ledger } from "./state";

export interface WorkerArchive {
  messages: string[];
  omitted: boolean;
}
const messageCap = 128;
const charCap = 48 * 1024;
const pageCap = 6000;
const invalid = (message: string) => new LocalToolRejected("invalid_request", message);

function boundary(text: string, at: number) {
  // A high surrogate must travel with the following character.
  return at > 0 && at < text.length && /[\uD800-\uDBFF]/.test(text[at - 1]!) ? at - 1 : at;
}

export function archiveMessages(answers: string[], fallback?: string): WorkerArchive | undefined {
  if (!answers.length) return fallback ? { messages: [fallback], omitted: true } : undefined;
  const messages: string[] = [];
  let left = charCap;
  for (let i = answers.length - 1; i >= 0; i--) {
    const text = answers[i]!;
    if (!left || messages.length >= messageCap) return { messages, omitted: true };
    if (text.length > left) {
      messages.unshift(text.slice(boundary(text, text.length - left)));
      return { messages, omitted: true };
    }
    messages.unshift(text);
    left -= text.length;
  }
  return { messages, omitted: false };
}

// Keep enough of the 16 MiB local document available for receipts,
// decisions, and mailbox operations. Never evict another worker's saved history.
export function archiveBudget(state: Ledger) {
  let remaining = 4 * 1024 * 1024;
  const size = (data?: WorkerArchive) =>
    data ? new TextEncoder().encode(JSON.stringify(data)).byteLength : 0;
  for (const run of state.runs) for (const d of run.dispatches) remaining -= size(d.transcript);
  return (d: Dispatch, next?: WorkerArchive) => {
    if (!next) return;
    remaining += size(d.transcript);
    if (size(next) <= remaining) d.transcript = next;
    else delete d.transcript;
    remaining -= size(d.transcript);
  };
}

// Where the next page starts: at a message, `offset` characters in. `seen` is a digest of everything
// before it, so adding an answer keeps a cursor and a change to what was already read does not.
interface Cursor {
  dispatch: string;
  position: number;
  offset: number;
  seen: string;
}
const cursorPrefix = "owr1_";
const base64url = (bytes: Uint8Array) =>
  btoa(String.fromCharCode(...bytes))
    .replaceAll("+", "-")
    .replaceAll("/", "_")
    .replace(/=+$/, "");
const writeCursor = (cursor: Cursor) =>
  cursorPrefix + base64url(new TextEncoder().encode(JSON.stringify(cursor)));

function readCursor(raw: string | number | undefined, dispatch: string): Cursor | undefined {
  if (raw === undefined) return undefined;
  let cursor: Cursor | undefined;
  if (typeof raw === "string" && raw.startsWith(cursorPrefix))
    try {
      const text = atob(raw.slice(cursorPrefix.length).replaceAll("-", "+").replaceAll("_", "/"));
      cursor = JSON.parse(
        new TextDecoder().decode(Uint8Array.from(text, (ch) => ch.charCodeAt(0))),
      ) as Cursor;
    } catch {
      // Refused below.
    }
  const count = (value: unknown) => Number.isSafeInteger(value) && (value as number) >= 0;
  if (!cursor || !count(cursor.position) || !count(cursor.offset))
    throw invalid("The worker-read cursor is invalid.");
  if (cursor.dispatch !== dispatch)
    throw invalid("The worker-read cursor belongs to a different Dispatch.");
  return cursor;
}

export async function pageMessages(
  d: Dispatch,
  input: Extract<Command, { action: "worker-read" }>,
) {
  if (input.source === "terminal") throw invalid("This local worker provides a transcript only.");
  const saved = d.transcript ?? archiveMessages([], d.answer);
  const messages = saved?.messages ?? [];
  const cursor = readCursor(input.cursor, d.id);
  let { position, offset } = cursor ?? { position: 0, offset: 0 };
  const seenAt = async () => {
    const read = [
      "misty-assistant",
      d.id,
      d.workerId ?? "",
      ...messages.slice(0, position),
      ...(offset ? [messages[position]!.slice(0, offset)] : []),
    ];
    const bytes = new TextEncoder().encode(JSON.stringify(read));
    return base64url(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes))).slice(0, 32);
  };
  if (
    cursor &&
    (position > messages.length ||
      (offset && offset >= (messages[position]?.length ?? 0)) ||
      cursor.seen !== (await seenAt()))
  )
    throw invalid("Worker output changed. Start a fresh worker-read without a cursor.");

  let left = pageCap;
  const page: { role: "assistant"; text: string; continued?: true; more?: true }[] = [];
  while (position < messages.length && page.length < (input.limit ?? 20) && left > 0) {
    const text = messages[position]!;
    const end = boundary(text, Math.min(text.length, offset + left));
    if (end === offset && text.length) break;
    page.push({
      role: "assistant",
      text: text.slice(offset, end),
      ...(offset ? { continued: true } : {}),
      ...(end < text.length ? { more: true } : {}),
    });
    left -= end - offset;
    if (end === text.length) {
      position++;
      offset = 0;
    } else {
      offset = end;
      break;
    }
  }
  const sourceIdentity = await seenAt();
  const nextCursor = writeCursor({ dispatch: d.id, position, offset, seen: sourceIdentity });
  const hasMore = position < messages.length;
  return {
    dispatchId: d.id,
    source: "transcript",
    sourceIdentity,
    provider: d.engine,
    transcript: {
      messages: page,
      nextCursor,
      limited: hasMore || !!saved?.omitted,
      returnedMessageCount: page.length,
    },
    cursor: nextCursor,
    hasMore,
    archived: !!d.released,
    fallbackReason: null,
    contentComplete: !saved?.omitted && !hasMore,
    warnings: saved?.omitted
      ? ["Only a bounded portion of the worker transcript is available."]
      : [],
  };
}
