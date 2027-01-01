import { useEffect } from "react";
import { notify } from "@misty-ui/desktop";
import {
  deleteDraft,
  draftsTopic,
  listDrafts,
  saveDraft,
} from "@misty/agent-kit/conversation/draftsApi";
import { subscribeAccountEvents } from "@api/accountEvents";
import { apiRequest } from "@api/client/request";
import { readAPIAuthToken } from "@api/client/session";
import { accountResets, useSessionsStore } from "@features/account";
import { useCurrentDeviceId, useHostsStore } from "@features/account/remoteDevices";
import { agentAccountId } from "@features/agents/runEvents";
import { spaceWindow } from "@app/windows";
import {
  useBotsStore,
  useServerConversations,
  useSessionRegistry,
} from "@features/agents/sessions";
import {
  errorTextOf,
  isOfflineLikeError,
  registerSyncFlusher,
  syncStatusActions,
  useSyncStatusStore,
} from "@features/account/sync";
import { requestOpenRoute } from "@shared/lib/openRoute";
import { showAgentChat, showChatOf } from "@features/bots/agentChat";
import { botsPath, useBotChats } from "@features/bots/botChats";
import { buildThreadPath, getBuildThread, getBuildThreadsState } from "./buildThreads";
import { getLocalRepositories, repositoryNameFromPath } from "./repositoryRegistry";
import { sharedRouteOf, sharedWorkspacePath } from "./shared/sharedRoute";
import { useSharedStore } from "./shared/sharedStore";
import { getWorkspaceCatalog } from "./workspaces/catalog";
import { currentWorkScope } from "./workspaces/workDraft";
import { workspaceThread } from "./workspaces/workspaceThread";
import {
  appendSessionDraft,
  deleteDraftByKey,
  flushNativeDraftsPersist,
  getAccountDraftBag,
  hydrateAccountDrafts,
  markDraftDeletedOnServer,
  markDraftSynced,
  mergeRemoteDrafts,
  openDraftsDialog,
  registerDraftAccountResolver,
  registerDraftMetadataResolver,
  resolveDraftIdentity,
  setCurrentDraftDeviceId,
  subscribeDraftChanges,
  useDraftsDialogStore,
  type DraftMetadata,
  type StoredDraftEntry,
} from "./workspaces/useSessionDraft";

export { openDraftsDialog, useDraftsDialogStore };

const PUSH_DEBOUNCE_MS = 1_200;
const DELETE_DEBOUNCE_MS = 300;
const FOCUS_REFRESH_MIN_MS = 15_000;
const MANUAL_REFRESH_MIN_MS = 2_000;

const PAGES: Record<string, DraftMetadata> = {
  browser: { title: "Browser agent", folderLabel: "Browser", route: "/browser" },
  files: { title: "Files agent", folderLabel: "Files", route: "/files" },
};
const BUDDY: DraftMetadata = { title: "Buddy", folderLabel: "Misty", route: "/build" };

/** A Bot's or workspace's draft names its owner and its chat, apart or as `owner:chat`. */
function ownerAndChat(draft: { workspaceId: string; target: string; targetId: string }) {
  const [owner = "", ...chat] = draft.targetId.split(":");
  return { ownerId: draft.workspaceId || owner, chatId: draft.target || chat.join(":") };
}

function botRoute(botId: string, chatId: string): string | undefined {
  const bot = useBotsStore.getState().botsById[botId];
  if (bot)
    return botsPath({
      bot: bot.botId,
      ...(chatId && chatId !== bot.sessionId ? { chat: chatId } : {}),
    });
  return botId ? botsPath({ bot: botId }) : undefined;
}

function sharedChatOf(chatId: string) {
  for (const [workspaceId, chats] of Object.entries(useSharedStore.getState().chats)) {
    const chat = chats.find((item) => item.id === chatId);
    if (!chat) continue;
    const { spaceId } = spaceWindow();
    return {
      title: chat.title,
      route: spaceId ? sharedWorkspacePath(spaceId, workspaceId, chatId) : undefined,
    };
  }
  return undefined;
}

/** Resolves human-readable title, folder/context label, and route for a draft target. */
export function resolveDraftMetadata(
  input: Pick<
    StoredDraftEntry,
    "scope" | "workspaceId" | "target" | "targetKind" | "targetId"
  >,
): DraftMetadata {
  const scope = input.scope || currentWorkScope();

  if (input.targetKind === "thread") {
    const threadId = input.targetId || input.target;
    const thread = getBuildThreadsState(scope).threads.find((item) => item.id === threadId);
    if (thread) {
      const repos = getLocalRepositories(scope);
      const folderName =
        repos.find((repo) => repo.id === thread.folderId)?.name ??
        repositoryNameFromPath(thread.folderPath);
      const folderLabel = thread.worktreeBranch
        ? `${folderName}, ${thread.worktreeBranch}`
        : folderName;
      return {
        title: thread.title || "New thread",
        folderLabel,
        route: buildThreadPath(thread.id),
      };
    }
    const serverConv = useServerConversations.getState().byId[threadId];
    if (serverConv) {
      return {
        title: serverConv.title || "Thread",
        folderLabel: "Build",
      };
    }
    const session = useSessionRegistry.getState().sessionsById[threadId];
    if (session) {
      return {
        title: session.agentName || "Thread",
        folderLabel: "Build",
      };
    }
    return { title: "Thread", folderLabel: "Build" };
  }

  if (input.targetKind === "bot") {
    const { ownerId: botId, chatId } = ownerAndChat(input);
    const bot = useBotsStore.getState().botsById[botId];
    const groupChat = useBotChats
      .getState()
      .chats.find((item) => item.id === chatId && item.group_id);
    const route = botRoute(botId, chatId);
    return {
      title: groupChat?.title || bot?.name || "Bot",
      folderLabel: groupChat ? `${bot?.name || "Bot"} group` : "Bot",
      ...(route ? { route } : {}),
    };
  }

  if (input.targetKind === "shared") {
    const chat = sharedChatOf(input.targetId || input.target);
    return {
      title: chat?.title || "Shared chat",
      folderLabel: "Shared workspace",
      ...(chat?.route ? { route: chat.route } : {}),
    };
  }

  if (input.targetKind === "page") {
    return PAGES[input.targetId.split(":")[0]!] ?? BUDDY;
  }

  if (input.targetKind === "workspace") {
    const { ownerId: workspaceId, chatId: target } = ownerAndChat(input);
    const workspace = getWorkspaceCatalog(scope).items.find((item) => item.id === workspaceId);
    const session = target ? useSessionRegistry.getState().sessionsById[target] : undefined;
    const serverConv = target ? useServerConversations.getState().byId[target] : undefined;
    return {
      title: session?.agentName || serverConv?.title || workspace?.name || "Workspace",
      folderLabel: workspace?.name || "Workspace",
      ...(getBuildThread(scope, target) ? { route: buildThreadPath(target) } : {}),
    };
  }

  return { title: "Unsent draft", folderLabel: "" };
}

/** Resolves a display name for the device that last edited a draft. */
export function resolveDraftDeviceName(deviceId: string): string {
  const id = deviceId.trim();
  if (!id) return "Other device";
  const host = useHostsStore.getState().devices.find((item) => item.id === id);
  if (host?.name?.trim()) return host.name.trim();
  const session = useSessionsStore.getState().sessions?.find((item) => item.device_id === id);
  if (session?.name?.trim()) return session.name.trim();
  return "Other device";
}

/** Says why a draft's own chat can't be opened here. Its text can still be taken along. */
function offerCopy(message: string, text: string): void {
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      notify({ message: "Draft copied" });
    } catch {
      notify({ tone: "error", message: "Could not copy draft to the clipboard." });
    }
  };
  notify({ message, action: { label: "Copy draft", onSelect: () => void copy() } });
}

/** Opens the chat/thread/bot/workspace corresponding to a draft so it is ready in the composer. */
export function openDraftTarget(entry: StoredDraftEntry): boolean {
  const scope = entry.scope || currentWorkScope();

  if (entry.targetKind === "thread") {
    const threadId = entry.targetId || entry.target;
    const thread = getBuildThreadsState(scope).threads.find(
      (item) => !item.archived && item.id === threadId,
    );
    if (thread) {
      requestOpenRoute(buildThreadPath(thread.id));
      return true;
    }
    const syncedRoute = showChatOf(threadId);
    if (syncedRoute) {
      requestOpenRoute(syncedRoute);
      return true;
    }
    const reg = useSessionRegistry.getState().sessionsById[threadId];
    if (reg && !reg.archived && reg.workspaceId) {
      requestOpenRoute(
        showAgentChat({
          workspaceId: reg.workspaceId,
          sessionId: reg.sessionId,
          title: reg.agentName || entry.title || "Agent",
          engine: reg.provider || "",
        }),
      );
      return true;
    }
    offerCopy("That thread isn’t on this computer yet.", entry.text);
    return false;
  }

  if (entry.targetKind === "bot") {
    const { ownerId, chatId } = ownerAndChat(entry);
    const { archived } = useBotsStore.getState().botsById[ownerId] ?? {};
    const route = botRoute(ownerId, archived ? "" : chatId);
    if (route) {
      requestOpenRoute(route);
      return true;
    }
    offerCopy("That Bot isn’t available on this device.", entry.text);
    return false;
  }

  if (entry.targetKind === "shared") {
    const route =
      entry.route && sharedRouteOf(entry.route)
        ? entry.route
        : sharedChatOf(entry.targetId || entry.target)?.route;
    if (route) {
      requestOpenRoute(route);
      return true;
    }
    offerCopy("Open the shared workspace to continue this draft.", entry.text);
    return false;
  }

  if (entry.targetKind === "page") {
    requestOpenRoute((PAGES[entry.targetId.split(":")[0]!] ?? BUDDY).route!);
    return true;
  }

  if (entry.targetKind === "workspace") {
    const { ownerId: workspaceId, chatId: target } = ownerAndChat(entry);
    const thread = workspaceThread(
      scope,
      workspaceId,
      target ? { id: target, title: entry.title } : undefined,
    );
    if (thread) {
      // The thread keeps its draft under a key of its own, so the text moves there.
      appendSessionDraft(scope, thread.id, thread.id, entry.text);
      deleteDraftByKey(resolveDraftIdentity(scope, workspaceId, target).accountId, entry.draftKey);
      requestOpenRoute(buildThreadPath(thread.id));
      return true;
    }
    offerCopy("That chat isn’t open on this computer.", entry.text);
    return false;
  }

  // Generic / cross-device draft (e.g. phone "new" draft): open Build and offer copy.
  requestOpenRoute("/build");
  offerCopy("This draft was started on another device.", entry.text);
  return true;
}

// Wire desktop metadata and account resolvers as soon as this module is loaded.
registerDraftMetadataResolver(resolveDraftMetadata);
registerDraftAccountResolver(agentAccountId);

let manualPullTrigger: (() => Promise<void>) | null = null;

/** Pulls synced drafts from `/v1/me/drafts` right away (throttled), e.g. when DraftsDialog opens. */
export function refreshDraftsNow(): void {
  void manualPullTrigger?.().catch(() => undefined);
}

/**
 * Keeps unsent drafts hydrated locally and synchronized with `/v1/me/drafts` across
 * the signed-in owner's devices. Never logs draft text and stays quiet while offline.
 */
export function useDraftsSync(account: string, signedIn: boolean): void {
  const deviceId = useCurrentDeviceId();
  const effectiveAccount = account || agentAccountId() || "local";

  useEffect(() => {
    setCurrentDraftDeviceId(deviceId);
  }, [deviceId]);

  useEffect(() => {
    void hydrateAccountDrafts(effectiveAccount);
  }, [effectiveAccount]);

  useEffect(() => {
    const onBeforeUnload = () => flushNativeDraftsPersist();
    window.addEventListener("beforeunload", onBeforeUnload);
    return () => {
      window.removeEventListener("beforeunload", onBeforeUnload);
      flushNativeDraftsPersist();
    };
  }, []);

  useEffect(() => {
    if (!signedIn || !account || account === "local") {
      manualPullTrigger = null;
      return;
    }

    let disposed = false;
    let lastPullAt = 0;
    let pulling: Promise<void> | null = null;
    const timers = new Map<string, ReturnType<typeof setTimeout>>();
    const inFlight = new Map<string, Promise<void>>();
    const pendingResync = new Set<string>();

    const hasAuth = async () => {
      if (disposed) return false;
      try {
        return Boolean(await readAPIAuthToken("/me/drafts"));
      } catch {
        return false;
      }
    };

    const syncOneKey = async (draftKey: string): Promise<void> => {
      if (disposed) return;
      if (inFlight.has(draftKey)) {
        pendingResync.add(draftKey);
        return;
      }

      const task = (async () => {
        if (!(await hasAuth())) return;
        const bag = getAccountDraftBag(account);
        const entry = Object.prototype.hasOwnProperty.call(bag.drafts, draftKey)
          ? bag.drafts[draftKey]
          : undefined;
        const tombstoneAt = Object.prototype.hasOwnProperty.call(bag.tombstones, draftKey)
          ? bag.tombstones[draftKey]
          : undefined;

        if (entry && entry.dirty && entry.text.trim()) {
          const pushedAt = entry.updatedAt;
          const syncId = `draft:${draftKey}`;
          const meta = resolveDraftMetadata(entry);
          const draftTitle = meta.title || entry.title || "Unsent draft";
          syncStatusActions.markSyncing(syncId, {
            kind: "draft",
            title: draftTitle,
            pendingCount: 1,
          });
          try {
            const saved = await saveDraft(apiRequest, {
              draft_key: entry.draftKey,
              target_kind: entry.targetKind,
              target_id: entry.targetId,
              title: meta.title || entry.title,
              folder_label: meta.folderLabel || entry.folderLabel,
              body: entry.text,
              updated_at: new Date(pushedAt).toISOString(),
              device_id: deviceId || entry.deviceId || "",
            });
            if (!disposed) {
              markDraftSynced(account, draftKey, pushedAt, saved, deviceId);
              syncStatusActions.removeItem(syncId);
            }
          } catch (cause) {
            if (!disposed) {
              if (isOfflineLikeError(cause)) {
                syncStatusActions.markOfflineWaiting(syncId, {
                  kind: "draft",
                  title: draftTitle,
                  pendingCount: 1,
                });
              } else {
                syncStatusActions.markSyncError(
                  syncId,
                  errorTextOf(cause, "Could not sync draft."),
                  {
                    kind: "draft",
                    title: draftTitle,
                    pendingCount: 1,
                  },
                );
              }
            }
          }
          return;
        }

        if ((!entry || !entry.text.trim()) && tombstoneAt !== undefined) {
          try {
            await deleteDraft(apiRequest, draftKey);
            if (!disposed) {
              markDraftDeletedOnServer(account, draftKey, tombstoneAt);
              syncStatusActions.removeItem(`draft:${draftKey}`);
            }
          } catch {
            // Offline or transient failure: tombstone remains and will retry on reconnect.
          }
        }
      })().finally(() => {
        inFlight.delete(draftKey);
        if (!disposed && pendingResync.delete(draftKey)) {
          void syncOneKey(draftKey);
        }
      });

      inFlight.set(draftKey, task);
      await task;
    };

    const scheduleKeySync = (draftKey: string, delayMs: number) => {
      if (disposed) return;
      const existing = timers.get(draftKey);
      if (existing !== undefined) clearTimeout(existing);
      timers.set(
        draftKey,
        setTimeout(() => {
          timers.delete(draftKey);
          void syncOneKey(draftKey);
        }, delayMs),
      );
    };

    const flushPendingChanges = async () => {
      if (disposed || !(await hasAuth())) return;
      const bag = getAccountDraftBag(account);
      const keys = new Set<string>();
      for (const entry of Object.values(bag.drafts)) {
        if (entry.dirty) keys.add(entry.draftKey);
      }
      for (const key of Object.keys(bag.tombstones)) {
        if (!Object.prototype.hasOwnProperty.call(bag.drafts, key)) keys.add(key);
      }
      await Promise.all([...keys].map((key) => syncOneKey(key)));
    };

    const pull = async (minIntervalMs = 0) => {
      if (disposed) return;
      if (minIntervalMs > 0 && Date.now() - lastPullAt < minIntervalMs) return;
      if (pulling) return pulling;
      pulling = (async () => {
        if (!(await hasAuth())) return;
        lastPullAt = Date.now();
        try {
          await hydrateAccountDrafts(account);
          const remote = await listDrafts(apiRequest);
          if (disposed) return;
          mergeRemoteDrafts(account, remote, deviceId);
          await flushPendingChanges();
        } catch {
          // Offline or server not yet upgraded; keep local drafts intact quietly.
        }
      })().finally(() => {
        pulling = null;
      });
      return pulling;
    };

    manualPullTrigger = () => pull(MANUAL_REFRESH_MIN_MS);
    const stopDraftFlusher = registerSyncFlusher(`drafts:${account}`, flushPendingChanges);

    void pull();

    const unsubChanges = subscribeDraftChanges((event) => {
      if (event.accountId !== account) return;
      if (event.kind === "delete") {
        syncStatusActions.removeItem(`draft:${event.draftKey}`);
      } else {
        const currentEntry = getAccountDraftBag(account).drafts[event.draftKey];
        const shown = useSyncStatusStore.getState().items[`draft:${event.draftKey}`];
        // Once is enough: this runs on every key.
        if (currentEntry?.dirty && currentEntry.text.trim() && shown?.state !== "syncing") {
          syncStatusActions.markSyncing(`draft:${event.draftKey}`, {
            kind: "draft",
            title: currentEntry.title || "Unsent draft",
            pendingCount: 1,
          });
        }
      }
      scheduleKeySync(
        event.draftKey,
        event.kind === "delete" ? DELETE_DEBOUNCE_MS : PUSH_DEBOUNCE_MS,
      );
    });

    const unsubEvents = subscribeAccountEvents(account, (event) => {
      if (event.topic === "reset" || (event.topic as string) === draftsTopic) {
        void pull();
      }
    });

    const unsubReset = accountResets.listen(() => {
      for (const timer of timers.values()) clearTimeout(timer);
      timers.clear();
    });

    const onWake = () => {
      if (document.visibilityState === "hidden") return;
      void pull(FOCUS_REFRESH_MIN_MS);
    };

    const onOnline = () => {
      void pull(0);
    };

    window.addEventListener("focus", onWake);
    window.addEventListener("online", onOnline);
    document.addEventListener("visibilitychange", onWake);

    return () => {
      disposed = true;
      manualPullTrigger = null;
      stopDraftFlusher();
      for (const timer of timers.values()) clearTimeout(timer);
      timers.clear();
      unsubChanges();
      unsubEvents();
      unsubReset();
      window.removeEventListener("focus", onWake);
      window.removeEventListener("online", onOnline);
      document.removeEventListener("visibilitychange", onWake);
    };
  }, [account, deviceId, signedIn]);
}
