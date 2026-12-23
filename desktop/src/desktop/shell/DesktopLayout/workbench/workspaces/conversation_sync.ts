import { useEffect } from "react";
import { notify } from "@misty/ui";
import {
  deleteConversation,
  type ServerConversation,
} from "@misty/work/conversation/conversations_api";
import { apiRequest } from "@/api/client/request";
import { useSessionsStore } from "@/features/account";
import {
  followConversations,
  savedConversations,
  startConversationUploads,
  useSessionRegistry,
  useWorkspaceThreadsStore,
  type SentConversation,
} from "@/features/sessions";
import { globalScopeKey, useNavigationOwner } from "@/desktop/shell/DesktopLayout/shell_modes";
import { useCurrentDeviceId } from "@/desktop/shell/DesktopLayout/workbench/bot_registry";
import { answerDeviceRequests } from "./device_requests";
import { followQueuedMessages } from "./queued_runs";
import { forgetSavedConversation, settleOpenTurns } from "./session_saving";

/** Applies what other devices did to this computer's conversations: new names, archived and deleted ones. */
export function applyServerConversations(
  account: string,
  rows: readonly ServerConversation[],
  sentBefore: readonly SentConversation[],
) {
  const registry = useSessionRegistry.getState();
  const byId = new Map(rows.map((row) => [row.id, row]));
  for (const { id, forgotten } of sentBefore) {
    const row = byId.get(id);
    if (forgotten) {
      // Deleted here while the server couldn't be reached.
      if (row) void deleteConversation(apiRequest, id).catch(() => undefined);
      continue;
    }
    const session = registry.sessionsById[id];
    if (!row) void forgetSavedConversation(account, id);
    if (!session || session.archived) continue;
    const title = row?.title || session.agentName;
    const archived = !row || Boolean(row.archived_at);
    if (archived || title !== session.agentName)
      registry.upsertSession({ ...session, agentName: title, archived });
  }
  useWorkspaceThreadsStore.setState((state) => ({
    threadBySession: {
      ...Object.fromEntries(
        rows.flatMap((row) => (row.thread_id ? [[row.id, row.thread_id]] : [])),
      ),
      ...state.threadBySession,
    },
  }));
}

/**
 * Only one window at a time picks up open turns and runs what other devices send, and the next one takes over when
 * it closes.
 */
function runInOneWindow(account: string, deviceId: string | null, scope: string): () => void {
  const closing = new AbortController();
  const settle = async () => {
    await settleOpenTurns(account).catch((error: unknown) =>
      console.warn("Open turns could not be picked up.", error),
    );
    if (closing.signal.aborted) return;
    const stops = deviceId
      ? [
          followQueuedMessages({ account, deviceId, scope }),
          answerDeviceRequests({ account, scope }),
        ]
      : [];
    await new Promise<void>((resolve) =>
      closing.signal.addEventListener("abort", () => resolve(), { once: true }),
    );
    for (const stop of stops) stop();
  };
  if (navigator.locks)
    void navigator.locks
      .request(`misty:conversation-turns:${account}`, { signal: closing.signal }, settle)
      .catch(() => undefined);
  else void settle();
  return () => closing.abort();
}

/** Keeps this computer's conversations on the server, and the account's list of them here. */
export function useConversationSync(account: string, signedIn: boolean) {
  const deviceId = useCurrentDeviceId();
  const owner = account || "local";
  const { profile, windowId } = useNavigationOwner();
  const scope = globalScopeKey(owner, profile, windowId);

  useEffect(() => {
    if (!savedConversations.available()) return;
    return runInOneWindow(owner, signedIn ? deviceId : null, scope);
  }, [deviceId, owner, scope, signedIn]);

  useEffect(() => {
    if (signedIn && !deviceId) void useSessionsStore.getState().load();
  }, [deviceId, signedIn]);

  useEffect(() => {
    if (!signedIn || owner === "local") return;
    return followConversations(
      owner,
      async () => (savedConversations.available() ? savedConversations.sentIds(owner) : []),
      (rows, known) => applyServerConversations(owner, rows, known),
    );
  }, [owner, signedIn]);

  useEffect(() => {
    if (!signedIn || !deviceId || owner === "local" || !savedConversations.available()) return;
    return startConversationUploads({
      account: owner,
      deviceId,
      threadOf: (id) => useWorkspaceThreadsStore.getState().threadBySession[id],
      archived: (id) => Boolean(useSessionRegistry.getState().sessionsById[id]?.archived),
      onFull: () =>
        notify({
          tone: "error",
          message:
            "Your account has no room for more conversations. Delete old ones to see new ones on your other devices.",
        }),
    });
  }, [deviceId, owner, signedIn]);
}
