import { useEffect } from "react";
import { notify } from "@misty/ui";
import {
  deleteDraft,
  draftsTopic,
  listDrafts,
  saveDraft,
} from "@misty/work/conversation/drafts_api";
import { subscribeAccountEvents } from "@/api/account_events";
import { apiRequest } from "@/api/client/request";
import { readAPIAuthToken } from "@/api/client/session";
import { accountResets, useSessionsStore } from "@/features/account";
import { useCurrentDeviceId, useHostsStore } from "@/features/account/remote_devices";
import { agentAccountId } from "@/features/agents/run_events";
import { spaceWindow } from "@/features/app-windows";
import { useBotsStore, useServerConversations, useSessionRegistry } from "@/features/sessions";
import {
  errorTextOf,
  isOfflineLikeError,
  registerSyncFlusher,
  syncStatusActions,
  useSyncStatusStore,
} from "@/features/sync";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { showAgentChat, showChatOf } from "@/desktop/shell/DesktopLayout/bots/agent_chat";
import { botsPath, useBotChats } from "@/desktop/shell/DesktopLayout/bots/bot_chats";
import { buildThreadPath, getBuildThread, getBuildThreadsState } from "./build_threads";
import { getLocalRepositories, repositoryNameFromPath } from "./repository_registry";
import { sharedRouteOf, sharedWorkspacePath } from "./shared/shared_route";
import { useSharedStore } from "./shared/shared_store";
import { getWorkspaceCatalog } from "./workspaces/catalog";
import { currentWorkScope } from "./workspaces/work_draft";
import { workspaceThread } from "./workspaces/workspace_thread";
import {
  appendSessionDraft,
  closeDraftsDialog,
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
} from "./workspaces/use_session_draft";

export { closeDraftsDialog, openDraftsDialog, useDraftsDialogStore };

const PUSH_DEBOUNCE_MS = 1_200;
const DELETE_DEBOUNCE_MS = 300;
const FOCUS_REFRESH_MIN_MS = 15_000;
const MANUAL_REFRESH_MIN_MS = 2_000;

function resolveScopeForLookup(scope: string): string {
  return scope || currentWorkScope();
}

/** Resolves human-readable title, folder/context label, and route for a draft target. */
export function resolveDraftMetadata(input: {
  accountId: string;
  scope: string;
  workspaceId: string;
  target: string;
  targetKind: StoredDraftEntry["targetKind"];
  targetId: string;
}): DraftMetadata {
  const scope = resolveScopeForLookup(input.scope);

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
    const sep = input.targetId.indexOf(":");
    const botId = input.workspaceId || (sep > 0 ? input.targetId.slice(0, sep) : input.targetId);
    const chatId = input.target || (sep > 0 ? input.targetId.slice(sep + 1) : "");
    const bot = useBotsStore.getState().botsById[botId];
    const groupChat = useBotChats
      .getState()
      .chats.find((item) => item.id === chatId && item.group_id);
    const route = bot
      ? botsPath({
          bot: bot.botId,
          ...(chatId && chatId !== bot.sessionId ? { chat: chatId } : {}),
        })
      : botId
        ? botsPath({ bot: botId })
        : undefined;
    return {
      title: groupChat?.title || bot?.name || "Bot",
      folderLabel: groupChat ? `${bot?.name || "Bot"} group` : "Bot",
      ...(route ? { route } : {}),
    };
  }

  if (input.targetKind === "shared") {
    const chatId = input.targetId || input.target;
    const chatsByWorkspace = useSharedStore.getState().chats;
    for (const [sharedWorkspaceId, chats] of Object.entries(chatsByWorkspace)) {
      const chat = chats.find((item) => item.id === chatId);
      if (chat) {
        const spaceId = spaceWindow().spaceId;
        return {
          title: chat.title || "Shared chat",
          folderLabel: "Shared workspace",
          ...(spaceId ? { route: sharedWorkspacePath(spaceId, sharedWorkspaceId, chat.id) } : {}),
        };
      }
    }
    return { title: "Shared chat", folderLabel: "Shared workspace" };
  }

  if (input.targetKind === "page") {
    const pageKind = input.targetId.split(":")[0] || "page";
    if (pageKind === "browser") {
      return { title: "Browser agent", folderLabel: "Browser", route: "/browser" };
    }
    if (pageKind === "files") {
      return { title: "Files agent", folderLabel: "Files", route: "/files" };
    }
    return { title: "Buddy", folderLabel: "Misty", route: "/build" };
  }

  if (input.targetKind === "workspace") {
    const sep = input.targetId.indexOf(":");
    const workspaceId =
      input.workspaceId || (sep > 0 ? input.targetId.slice(0, sep) : input.targetId);
    const target = input.target || (sep > 0 ? input.targetId.slice(sep + 1) : "");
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

async function copyDraftFallback(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    notify({ message: "Draft copied" });
  } catch {
    notify({ tone: "error", message: "Could not copy draft to the clipboard." });
  }
}

/** Opens the chat/thread/bot/workspace corresponding to a draft so it is ready in the composer. */
export function openDraftTarget(entry: StoredDraftEntry): boolean {
  const scope = resolveScopeForLookup(entry.scope);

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
    notify({
      message: "That thread isn’t on this computer yet.",
      action: { label: "Copy draft", onSelect: () => void copyDraftFallback(entry.text) },
    });
    return false;
  }

  if (entry.targetKind === "bot") {
    const sep = entry.targetId.indexOf(":");
    const botId = entry.workspaceId || (sep > 0 ? entry.targetId.slice(0, sep) : entry.targetId);
    const chatId = entry.target || (sep > 0 ? entry.targetId.slice(sep + 1) : "");
    const bot = useBotsStore.getState().botsById[botId];
    if (bot && !bot.archived) {
      requestOpenRoute(
        botsPath({
          bot: bot.botId,
          ...(chatId && chatId !== bot.sessionId ? { chat: chatId } : {}),
        }),
      );
      return true;
    }
    if (botId) {
      requestOpenRoute(botsPath({ bot: botId }));
      return true;
    }
    notify({
      message: "That Bot isn’t available on this device.",
      action: { label: "Copy draft", onSelect: () => void copyDraftFallback(entry.text) },
    });
    return false;
  }

  if (entry.targetKind === "shared") {
    const chatId = entry.targetId || entry.target;
    if (entry.route && sharedRouteOf(entry.route)) {
      requestOpenRoute(entry.route);
      return true;
    }
    const chatsByWorkspace = useSharedStore.getState().chats;
    const spaceId = spaceWindow().spaceId;
    if (spaceId) {
      for (const [sharedWorkspaceId, chats] of Object.entries(chatsByWorkspace)) {
        if (chats.some((item) => item.id === chatId)) {
          requestOpenRoute(sharedWorkspacePath(spaceId, sharedWorkspaceId, chatId));
          return true;
        }
      }
    }
    notify({
      message: "Open the shared workspace to continue this draft.",
      action: { label: "Copy draft", onSelect: () => void copyDraftFallback(entry.text) },
    });
    return false;
  }

  if (entry.targetKind === "page") {
    const pageKind = entry.targetId.split(":")[0] || "";
    if (pageKind === "browser") {
      requestOpenRoute("/browser");
      return true;
    }
    if (pageKind === "files") {
      requestOpenRoute("/files");
      return true;
    }
    requestOpenRoute("/build");
    return true;
  }

  if (entry.targetKind === "workspace") {
    const sep = entry.targetId.indexOf(":");
    const workspaceId =
      entry.workspaceId || (sep > 0 ? entry.targetId.slice(0, sep) : entry.targetId);
    const target = entry.target || (sep > 0 ? entry.targetId.slice(sep + 1) : "");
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
    notify({
      message: "That chat isn’t open on this computer.",
      action: { label: "Copy draft", onSelect: () => void copyDraftFallback(entry.text) },
    });
    return false;
  }

  // Generic / cross-device draft (e.g. phone "new" draft): open Build and offer copy.
  requestOpenRoute("/build");
  notify({
    message: "This draft was started on another device.",
    action: { label: "Copy draft", onSelect: () => void copyDraftFallback(entry.text) },
  });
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
          const meta = resolveDraftMetadata({
            accountId: account,
            scope: entry.scope,
            workspaceId: entry.workspaceId,
            target: entry.target,
            targetKind: entry.targetKind,
            targetId: entry.targetId,
          });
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
