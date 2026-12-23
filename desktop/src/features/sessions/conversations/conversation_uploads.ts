import { apiRequest } from "@/api/client/request";
import {
  errorStatus,
  putTurns,
  saveConversation,
} from "@misty/work/conversation/conversations_api";
import { savedConversations, type UnsentConversation } from "./saved_conversations";

export interface UploadContext {
  account: string;
  deviceId: string;
  threadOf: (conversation: string) => string | undefined;
  archived: (conversation: string) => boolean;
  /** Called once when the account has no room left, until an upload works again. */
  onFull: () => void;
}

const statusOf = (state: string | null) =>
  state === "needs_you" ? "needs_you" : state === "running" ? "working" : "idle";

async function send(context: UploadContext, unsent: UnsentConversation): Promise<void> {
  const { account, deviceId } = context;
  const change = {
    workspace_id: unsent.workspaceId,
    thread_id: context.threadOf(unsent.conversation),
    device_id: deviceId,
    engine_id: unsent.engineId,
    title: unsent.title,
    status: statusOf(unsent.openState),
    active_run_id: unsent.openTurn ?? undefined,
    archived: context.archived(unsent.conversation) || undefined,
  };
  let { revision } = unsent;
  const sentAs = JSON.stringify(change);
  if (!revision || unsent.sentAs !== sentAs) {
    const row = await saveConversation(apiRequest, unsent.conversation, change, revision);
    if (!row) return savedConversations.forget(account, unsent.conversation);
    revision = row.revision;
  }
  const turns = unsent.turns.flatMap(({ document, ...turn }) =>
    document === null ? [] : [{ ...turn, document }],
  );
  if (turns.length) {
    try {
      await putTurns(apiRequest, unsent.conversation, turns);
    } catch (error) {
      const status = errorStatus(error);
      if (status === 404) return savedConversations.forget(account, unsent.conversation);
      // The server will never take these turns, so they must not hold up the ones after them.
      if (status !== 400) throw error;
    }
  }
  await savedConversations.markSent(account, unsent.conversation, {
    revision,
    sentAs,
    turns: unsent.turns.map(({ id, change }) => ({ id, change })),
  });
}

const retryMs = (failures: number) => Math.min(300_000, 5_000 * 2 ** Math.min(failures, 6));

let current: { wake: () => void } | undefined;

/** Tells the uploader that something was saved. */
export const uploadSoon = () => current?.wake();

/** Sends what this computer saved to the server, in order, and tries again when the server can't be reached. */
export function startConversationUploads(context: UploadContext): () => void {
  let stopped = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let working = false;
  let again = false;
  let failures = 0;
  let full = false;

  const drain = async () => {
    while (!stopped) {
      const unsent = await savedConversations.unsent(context.account);
      if (!unsent || stopped) return;
      await send(context, unsent);
      full = false;
    }
  };

  const run = async () => {
    if (working) {
      again = true;
      return;
    }
    working = true;
    clearTimeout(timer);
    timer = undefined;
    try {
      // Every window saves, and one at a time sends.
      if (typeof navigator !== "undefined" && navigator.locks)
        await navigator.locks.request(`misty:conversation-uploads:${context.account}`, drain);
      else await drain();
      failures = 0;
    } catch (error) {
      if (errorStatus(error) === 507 && !full) {
        full = true;
        context.onFull();
      }
      if (!stopped) timer = setTimeout(() => void run(), retryMs(failures++));
    } finally {
      working = false;
      if (again && !stopped && !timer) {
        again = false;
        void run();
      }
    }
  };

  const wake = () => {
    if (!stopped && !timer) void run();
  };
  const online = () => {
    clearTimeout(timer);
    timer = undefined;
    wake();
  };
  const mine = { wake };
  current = mine;
  window.addEventListener("online", online);
  wake();
  return () => {
    stopped = true;
    clearTimeout(timer);
    window.removeEventListener("online", online);
    if (current === mine) current = undefined;
  };
}
