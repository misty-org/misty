import type { ServerRequest } from "@misty/live/conversation/conversationsApi";
import { canonicalJsonStringify } from "./canonicalJson";
import { randomRequestId, type HostConnectionPort } from "./hostConnection";
import type { ApprovalPolicyMode } from "./hostTypes";

/** The account event that says a conversation's waiting messages changed. Its ID is the conversation's. */
export const queuedMessageTopic = "queued_message";

/** A file that was sent to the server and waits there for the computer. */
export interface QueuedAttachment {
  id: string;
  name: string;
  mime: string;
  sha256: string;
}

/** What the sending device signs. Settings that are left out stay as they are in the conversation. */
export interface MessageRequest {
  session: string;
  text: string;
  model?: string;
  effort?: string;
  approval_policy?: ApprovalPolicyMode;
  attachments?: QueuedAttachment[];
}

/** A message to a Bot. Its engine, model and instructions come from its signed card, never from the message. */
export interface BotMessageRequest {
  /** The conversation. */
  session: string;
  bot_id: string;
  text: string;
  attachments?: QueuedAttachment[];
  /** The Bot stops its current step, reads this and carries on with the same job. */
  interrupt_now?: boolean;
  /** The group of Bots this was said in. The Bot reads there what the others said. */
  group_id?: string;
}

interface QueuedMessageRow {
  id: string;
  session_id: string;
  target_device_id: string;
  from_device_id: string;
  op: string;
  args: string;
  state: "waiting" | "taken" | "refused";
  refusal?: string;
  created_at: string;
}

export interface QueuedMessage {
  id: string;
  sessionId: string;
  computerId: string;
  fromDeviceId: string;
  op: string;
  state: QueuedMessageRow["state"];
  /** Why the computer won't run it. */
  refusal?: string;
  createdAt: string;
  text: string;
  attachments: QueuedAttachment[];
  /** A Bot reads it at once instead of after its job. */
  interrupts: boolean;
}

const path = "/me/queued-messages";
const at = (id: string) => `${path}/${encodeURIComponent(id)}`;

function signedArgs(args: string): Partial<MessageRequest & BotMessageRequest> {
  try {
    return (JSON.parse(args) as Partial<MessageRequest & BotMessageRequest> | null) ?? {};
  } catch {
    return {};
  }
}

function readRow(row: QueuedMessageRow): QueuedMessage {
  const { text, attachments, interrupt_now } = signedArgs(row.args);
  return {
    id: row.id,
    sessionId: row.session_id,
    computerId: row.target_device_id,
    fromDeviceId: row.from_device_id,
    op: row.op,
    state: row.state,
    refusal: row.refusal || undefined,
    createdAt: row.created_at,
    text: typeof text === "string" ? text : "",
    attachments: Array.isArray(attachments) ? attachments : [],
    interrupts: interrupt_now === true,
  };
}

/** The messages that wait, in the order they will run. */
export async function listQueuedMessages(
  request: ServerRequest,
  only: { session?: string; computer?: string } = {},
): Promise<QueuedMessage[]> {
  const filters = [
    only.session && `session_id=${encodeURIComponent(only.session)}`,
    only.computer && `device_id=${encodeURIComponent(only.computer)}`,
  ].filter(Boolean);
  const answer = await request<{ messages?: QueuedMessageRow[] }>(
    filters.length ? `${path}?${filters.join("&")}` : path,
  );
  return (answer.messages ?? []).map(readRow);
}

/**
 * Leaves a message for a computer. It runs at once when the computer is awake, and waits for that computer when it
 * isn't. Sending again with the same ID never makes a second message.
 */
export async function sendQueuedMessage(
  request: ServerRequest,
  sign: HostConnectionPort["sign"],
  message: { computerId: string; id?: string } & (
    | { op: "conversation.message"; args: MessageRequest }
    | { op: "bot.message"; args: BotMessageRequest }
  ),
): Promise<string> {
  const { computerId, op, id = randomRequestId() } = message;
  const args = canonicalJsonStringify(message.args);
  const proof = await sign({ requestId: id, targetDeviceId: computerId, op, args });
  await request(path, {
    method: "POST",
    body: JSON.stringify({
      id,
      target_device_id: computerId,
      op,
      args,
      proof,
      attachments: (message.args.attachments ?? []).map((file) => file.id),
    }),
  });
  return id;
}

/** The job, and the run, a message to a Bot starts. */
export const botRunId = (messageId: string) => `queued_${messageId}`;

/** The most one attached file can hold (64 MiB). */
export const largestAttachment = 64 * 1024 * 1024;

/** The most files one draft message can hold. */
export const mostAttachmentsPerDraft = 16;

/** Refuses a file that can't go with a message, and says why. */
export function checkAttachment({ name, size }: { name: string; size: number }) {
  if (!size) throw new Error(`${name} is empty.`);
  if (size > largestAttachment) throw new Error(`${name} is larger than 64 MiB.`);
}

/** Sends a file ahead of the message it goes with. `sha256` is what the message is signed with, in hex. */
export async function uploadAttachment(
  request: ServerRequest,
  file: { name: string; mime: string; sha256: string; bytes: Uint8Array<ArrayBuffer> },
): Promise<QueuedAttachment> {
  const { name, mime, sha256, bytes } = file;
  checkAttachment({ name, size: bytes.length });
  const id = randomRequestId();
  await request(`/me/queued-attachments/${id}`, {
    method: "PUT",
    headers: { "Content-Type": "application/octet-stream" },
    body: bytes,
  });
  return { id, name, mime, sha256 };
}

/** Takes back a message that hasn't started. */
export async function cancelQueuedMessage(request: ServerRequest, id: string): Promise<void> {
  await request(at(id), { method: "DELETE" });
}

export async function reorderQueuedMessages(
  request: ServerRequest,
  session: string,
  ids: readonly string[],
): Promise<void> {
  await request(`${path}/order`, {
    method: "PUT",
    body: JSON.stringify({ session_id: session, ids }),
  });
}
