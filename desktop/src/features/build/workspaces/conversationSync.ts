import { useEffect } from "react";
import { notify } from "@misty-ui/desktop";
import {
  deleteConversation,
  type ServerConversation,
} from "@misty/agent-kit/conversation/conversationsApi";
import { botTopic } from "@misty/agent-kit/bots/botsApi";
import { subscribeAccountEvents } from "@api/accountEvents";
import { apiRequest } from "@api/client/request";
import { useSessionsStore } from "@features/account";
import {
  computerDevicesOf,
  useHostsStore,
  useCurrentDeviceId,
} from "@features/account/remoteDevices";
import {
  classifySessionStatus,
  followConversations,
  parseBotWorkspaceId,
  savedConversations,
  startConversationUploads,
  useBotsStore,
  useSessionRegistry,
  useWorkspaceThreadsStore,
  type SentConversation,
} from "@features/agents/sessions";
import { globalScopeKey, useNavigationOwner } from "@app/shell/shellModes";
import { joinBuddy } from "@features/agents/page-agents/buddyTurns";
import { followEndedChats } from "@features/agents/transcript";
import { answerDeviceRequests } from "./deviceRequests";
import { followSettings } from "./followSettings";
import { followThreads } from "./followThreads";
import { followQueuedMessages } from "./queuedRuns";
import { forgetSavedConversation, settleOpenTurns } from "./sessionSaving";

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
  // A Bot can be at work for another device.
  for (const row of rows) {
    const session = parseBotWorkspaceId(row.workspace_id) && registry.sessionsById[row.id];
    const status = classifySessionStatus(row.status);
    if (session && session.status !== status) registry.updateStatus(row.id, status, "");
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
 * Only one window at a time picks up the open turns of other computers and runs what other devices send.
 * The next one takes over when it closes.
 */
function runInOneWindow(
  account: string,
  signedIn: boolean,
  deviceId: string | null,
  scope: string,
): () => void {
  const closing = new AbortController();
  const settle = async () => {
    await settleOpenTurns(account).catch((error: unknown) =>
      console.warn("Open turns could not be picked up.", error),
    );
    if (closing.signal.aborted) return;
    const stops = [joinBuddy({ account, deviceId: deviceId ?? "", scope })];
    if (signedIn && deviceId)
      stops.push(
        followQueuedMessages({ account, deviceId, scope }),
        answerDeviceRequests({ account, scope }),
      );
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

  // What follows here needs the list of chats on every page, not only where Build shows it.
  useEffect(() => void useSessionRegistry.getState().hydrate(owner), [owner]);

  useEffect(() => {
    if (!savedConversations.available()) return;
    return runInOneWindow(owner, signedIn, deviceId, scope);
  }, [deviceId, owner, scope, signedIn]);

  useEffect(() => {
    if (!signedIn || !savedConversations.available()) return;
    const stops = [
      followThreads(owner),
      followSettings({ account: owner, deviceId: deviceId ?? "", scope }),
    ];
    return () => stops.forEach((stop) => stop());
  }, [deviceId, owner, scope, signedIn]);

  useEffect(followEndedChats, []);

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

/** Keeps the owner's Bots the same as on their other devices. */
export function useBotSync(account: string, signedIn: boolean) {
  const devices = useHostsStore((state) => state.devices);
  useEffect(() => {
    useBotsStore
      .getState()
      .nameComputers(
        Object.fromEntries(computerDevicesOf(devices).map(({ id, name }) => [id, name])),
      );
  }, [devices]);
  useEffect(() => {
    if (!signedIn || !account) return;
    const update = () => void useBotsStore.getState().hydrate(account);
    update();
    const stop = subscribeAccountEvents(account, ({ topic }) => {
      if (topic === "reset" || topic === botTopic) update();
    });
    window.addEventListener("online", update);
    return () => {
      window.removeEventListener("online", update);
      stop();
    };
  }, [account, signedIn]);
}
