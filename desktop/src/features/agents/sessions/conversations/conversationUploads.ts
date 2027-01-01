import { apiRequest } from "@api/client/request";
import { putTurns, saveConversation } from "@misty/agent-kit/conversation/conversationsApi";
import { errorStatus } from "@misty/core/request";
import {
  errorTextOf,
  isOfflineLikeError,
  reconcileUnsentConversations,
  registerSyncFlusher,
  syncStatusActions,
} from "@features/account/sync";
import { savedConversations, type UnsentConversation } from "./savedConversations";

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

let current: { wake: () => void; flush: () => Promise<void> } | undefined;

/** Tells the uploader that something was saved. */
export const uploadSoon = () => current?.wake();

/** Flushes pending conversation turn uploads immediately and resolves when the queue settles. */
export const flushConversationUploadsNow = (): Promise<void> =>
  current ? current.flush() : Promise.resolve();

/** Sends what this computer saved to the server, in order, and tries again when the server can't be reached. */
export function startConversationUploads(context: UploadContext): () => void {
  let stopped = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let working = false;
  let again = false;
  let failures = 0;
  let full = false;
  let activeRun: Promise<void> | null = null;
  let currentUnsent: UnsentConversation | null = null;

  const drain = async () => {
    while (!stopped) {
      const unsent = await savedConversations.unsent(context.account);
      if (!unsent || stopped) {
        currentUnsent = null;
        return;
      }
      currentUnsent = unsent;
      const pendingTurns = Math.max(1, unsent.turns.length);
      const title = unsent.title || "Conversation";
      syncStatusActions.markSyncing(unsent.conversation, {
        kind: "thread",
        title,
        pendingCount: pendingTurns,
      });
      await send(context, unsent);
      syncStatusActions.markSynced(unsent.conversation, {
        kind: "thread",
        title,
      });
      currentUnsent = null;
      full = false;
    }
  };

  const run = async (throwOnError = false) => {
    if (working) {
      again = true;
      if (activeRun) await activeRun;
      return;
    }
    working = true;
    clearTimeout(timer);
    timer = undefined;
    const task = (async () => {
      try {
        // Every window saves, and one at a time sends.
        if (typeof navigator !== "undefined" && navigator.locks)
          await navigator.locks.request(`misty:conversation-uploads:${context.account}`, drain);
        else await drain();
        failures = 0;
      } catch (error) {
        const failed = currentUnsent;
        if (failed) {
          const pendingTurns = Math.max(1, failed.turns.length);
          const title = failed.title || "Conversation";
          if (isOfflineLikeError(error)) {
            syncStatusActions.markOfflineWaiting(failed.conversation, {
              kind: "thread",
              title,
              pendingCount: pendingTurns,
            });
          } else {
            syncStatusActions.markSyncError(
              failed.conversation,
              errorTextOf(error, "Could not upload conversation turns."),
              {
                kind: "thread",
                title,
                pendingCount: pendingTurns,
              },
            );
          }
        }
        if (errorStatus(error) === 507 && !full) {
          full = true;
          context.onFull();
        }
        if (!stopped) timer = setTimeout(() => void run(), retryMs(failures++));
        if (throwOnError) throw error;
      } finally {
        working = false;
        activeRun = null;
        if (again && !stopped && !timer) {
          again = false;
          void run();
        }
      }
    })();
    activeRun = task;
    await task;
  };

  const wake = () => {
    if (!stopped && !timer) void run();
  };
  const flush = async () => {
    if (stopped) return;
    clearTimeout(timer);
    timer = undefined;
    await reconcileUnsentConversations(context.account);
    await run(true);
  };
  const online = () => {
    clearTimeout(timer);
    timer = undefined;
    wake();
  };
  const mine = { wake, flush };
  current = mine;
  const stopFlusher = registerSyncFlusher(`conversation-uploads:${context.account}`, flush);
  window.addEventListener("online", online);
  void reconcileUnsentConversations(context.account);
  wake();
  return () => {
    stopped = true;
    clearTimeout(timer);
    stopFlusher();
    window.removeEventListener("online", online);
    if (current === mine) current = undefined;
  };
}
