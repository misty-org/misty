import { useEffect } from "react";
import { subscribeAccountEvents } from "@api/accountEvents";
import { apiRequest } from "@api/client/request";
import { readAPIAuthToken } from "@api/client/session";
import { useCurrentDeviceId } from "@features/account/remoteDevices";
import { registerSyncFlusher } from "@features/account/sync";
import { diskPathOf, parseRemoteFolder } from "@misty/core/project/remoteFolder";
import {
  getBuildThreadsState,
  mergeRemoteBuildThreads,
  subscribeBuildThreadMutations,
  type BuildThread,
  type SyncedBuildThread,
} from "./buildThreads";
import { isEmptyChat } from "./list/listView";
import { getLocalRepositories, repositoryNameFromPath } from "./repositoryRegistry";
import { localPlatformInfo } from "./workspaces/workspaceSessionSupport";

export const buildThreadsTopic = "build_threads";

const buildThreadsPath = "/me/build-threads";
const PUSH_DEBOUNCE_MS = 1_000;
const FOCUS_REFRESH_MIN_MS = 15_000;

function folderNameFor(scope: string, thread: BuildThread): string {
  if (thread.folderName?.trim()) return thread.folderName.trim();
  const repo = getLocalRepositories(scope).find((item) => item.id === thread.folderId);
  if (repo?.name?.trim()) return repo.name.trim();
  return repositoryNameFromPath(diskPathOf(thread.folderPath));
}

function threadHostDeviceId(thread: BuildThread, currentDeviceId: string | null): string {
  const remoteFolder =
    parseRemoteFolder(thread.checkoutPath) ?? parseRemoteFolder(thread.folderPath);
  if (remoteFolder?.kind === "device") return remoteFolder.name;
  const raw = thread.hostDeviceId?.trim() || thread.deviceId?.trim() || currentDeviceId || "";
  return raw.startsWith("device:") ? raw.slice(7).trim() : raw;
}

function threadHostDeviceName(
  thread: BuildThread,
  hostDeviceId: string,
  currentDeviceId: string | null,
  localLabel: string,
): string {
  if (thread.hostDeviceName?.trim()) return thread.hostDeviceName.trim();
  if (thread.deviceName?.trim()) return thread.deviceName.trim();
  if (!hostDeviceId || (currentDeviceId && hostDeviceId === currentDeviceId)) return localLabel;
  return hostDeviceId;
}

/** An older server refuses a field it doesn't know, so a note goes there only once it has shown that it keeps them. */
let keepsNotes = false;
const seen = (threads: readonly SyncedBuildThread[]) => {
  if (threads.some((thread) => typeof thread?.note === "string")) keepsNotes = true;
};

export async function fetchRemoteBuildThreads(): Promise<SyncedBuildThread[]> {
  const response = await apiRequest<{ threads?: SyncedBuildThread[] }>(buildThreadsPath);
  const threads = Array.isArray(response?.threads) ? response.threads : [];
  seen(threads);
  return threads;
}

export async function pushBuildThread(
  scope: string,
  thread: BuildThread,
  currentDeviceId: string | null,
  localLabel: string,
): Promise<SyncedBuildThread> {
  const hostDeviceId = threadHostDeviceId(thread, currentDeviceId);
  const hostDeviceName = threadHostDeviceName(thread, hostDeviceId, currentDeviceId, localLabel);
  const saved = await apiRequest<SyncedBuildThread>(buildThreadsPath, {
    method: "PUT",
    body: JSON.stringify({
      thread_id: thread.id,
      host_device_id: hostDeviceId,
      host_device_name: hostDeviceName,
      folder_id: thread.folderId,
      folder_name: folderNameFor(scope, thread),
      // SECURITY.md §5: never upload raw local filesystem paths to the server.
      folder_path: "",
      checkout_path: "",
      worktree_mode: thread.worktreeMode,
      worktree_branch: thread.worktreeBranch ?? "",
      title: thread.title,
      engine: thread.engine ?? "",
      archived: Boolean(thread.archived),
      ...(keepsNotes ? { note: thread.note?.trim() ?? "" } : {}),
      updated_at: new Date(thread.updatedAt || Date.now()).toISOString(),
    }),
  });
  const knewNotes = keepsNotes;
  seen([saved]);
  // The first answer of a newer server says that the note can go along too.
  return !knewNotes && keepsNotes && thread.note?.trim()
    ? pushBuildThread(scope, thread, currentDeviceId, localLabel)
    : saved;
}

export async function deleteRemoteBuildThread(threadId: string): Promise<void> {
  await apiRequest(`${buildThreadsPath}?thread_id=${encodeURIComponent(threadId)}`, {
    method: "DELETE",
  }).catch((error: { status?: unknown }) => {
    if (error?.status !== 404) throw error;
  });
}

/**
 * Synchronizes Build thread metadata with `/v1/me/build-threads` on sign-in, local mutations,
 * reconnect, and realtime `"build_threads"` events so offline computers' threads stay visible
 * and open read-only from server-saved turns on every other device.
 */
export function useBuildThreadsSync(account: string, scope: string, enabled: boolean): void {
  const currentDeviceId = useCurrentDeviceId();

  useEffect(() => {
    if (!enabled || !account || account === "local" || !scope) return;

    let disposed = false;
    let applyingRemote = false;
    let lastPullAt = 0;
    let pulling: Promise<void> | null = null;
    const localLabel = localPlatformInfo().label || "This computer";
    const pushTimers = new Map<string, ReturnType<typeof setTimeout>>();
    const pendingUpserts = new Set<string>();
    const pendingDeletes = new Set<string>();

    const hasAuth = async () => {
      if (disposed) return false;
      try {
        return Boolean(await readAPIAuthToken(buildThreadsPath));
      } catch {
        return false;
      }
    };

    const pushThreadById = async (threadId: string) => {
      if (disposed || !(await hasAuth())) return;
      const thread = getBuildThreadsState(scope).threads.find((item) => item.id === threadId);
      // A chat nobody wrote in yet is only a tab here, so other devices don't hear of it.
      if (!thread || isEmptyChat(thread)) {
        pendingUpserts.delete(threadId);
        return;
      }
      try {
        await pushBuildThread(scope, thread, currentDeviceId, localLabel);
        pendingUpserts.delete(threadId);
      } catch {
        // Offline or server not upgraded yet; keep queued for reconnect.
        pendingUpserts.add(threadId);
      }
    };

    const deleteThreadById = async (threadId: string) => {
      if (disposed || !(await hasAuth())) return;
      try {
        await deleteRemoteBuildThread(threadId);
        pendingDeletes.delete(threadId);
      } catch {
        pendingDeletes.add(threadId);
      }
    };

    const flushPending = async () => {
      if (disposed || !(await hasAuth())) return;
      for (const timer of pushTimers.values()) clearTimeout(timer);
      pushTimers.clear();
      const upserts = [...pendingUpserts];
      const deletes = [...pendingDeletes];
      await Promise.all([
        ...upserts.map((id) => pushThreadById(id)),
        ...deletes.map((id) => deleteThreadById(id)),
      ]);
    };

    const pull = async (minIntervalMs = 0) => {
      if (disposed) return;
      if (minIntervalMs > 0 && Date.now() - lastPullAt < minIntervalMs) return;
      if (pulling) return pulling;
      pulling = (async () => {
        if (!(await hasAuth())) return;
        lastPullAt = Date.now();
        try {
          const remote = await fetchRemoteBuildThreads();
          if (disposed) return;

          const remoteById = new Map(remote.map((item) => [item.thread_id, item]));
          applyingRemote = true;
          try {
            mergeRemoteBuildThreads(scope, remote, currentDeviceId);
          } finally {
            applyingRemote = false;
          }

          // Push local computer's own threads that are missing or newer than the server copy.
          const localThreads = getBuildThreadsState(scope).threads;
          for (const thread of localThreads) {
            if (thread.remoteOnly || pendingDeletes.has(thread.id)) continue;
            const existing = remoteById.get(thread.id);
            const remoteUpdatedAt = existing ? Date.parse(existing.updated_at) || 0 : 0;
            if (!existing || thread.updatedAt > remoteUpdatedAt + 1_000) {
              pendingUpserts.add(thread.id);
            }
          }
          await flushPending();
        } catch {
          // Offline or server not yet upgraded; keep local Build threads intact.
        }
      })().finally(() => {
        pulling = null;
      });
      return pulling;
    };

    const scheduleUpsert = (threadId: string) => {
      pendingDeletes.delete(threadId);
      pendingUpserts.add(threadId);
      const prev = pushTimers.get(threadId);
      if (prev !== undefined) clearTimeout(prev);
      pushTimers.set(
        threadId,
        setTimeout(() => {
          pushTimers.delete(threadId);
          void pushThreadById(threadId);
        }, PUSH_DEBOUNCE_MS),
      );
    };

    const unsubMutations = subscribeBuildThreadMutations((event) => {
      if (disposed || applyingRemote) return;
      if (event.kind === "delete") {
        pendingUpserts.delete(event.threadId);
        const prev = pushTimers.get(event.threadId);
        if (prev !== undefined) {
          clearTimeout(prev);
          pushTimers.delete(event.threadId);
        }
        pendingDeletes.add(event.threadId);
        void deleteThreadById(event.threadId);
        return;
      }
      scheduleUpsert(event.threadId);
    });

    const unsubEvents = subscribeAccountEvents(account, (event) => {
      if (event.topic === "reset" || event.topic === buildThreadsTopic) {
        void pull();
      }
    });

    const stopFlusher = registerSyncFlusher(`build-threads:${account}`, flushPending);

    const onWake = () => {
      if (document.visibilityState === "hidden") return;
      void pull(FOCUS_REFRESH_MIN_MS);
    };
    const onOnline = () => {
      void pull(0);
    };

    void pull();
    window.addEventListener("focus", onWake);
    window.addEventListener("online", onOnline);
    document.addEventListener("visibilitychange", onWake);

    return () => {
      disposed = true;
      stopFlusher();
      for (const timer of pushTimers.values()) clearTimeout(timer);
      pushTimers.clear();
      unsubMutations();
      unsubEvents();
      window.removeEventListener("focus", onWake);
      window.removeEventListener("online", onOnline);
      document.removeEventListener("visibilitychange", onWake);
    };
  }, [account, currentDeviceId, enabled, scope]);
}
