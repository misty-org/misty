import { deleteWorkspaceThread, listWorkspaceThreads, threadFromApi, threadName, upsertWorkspaceThread, type WorkspaceThread } from "@misty/work/workspaces/workspace_threads";
import { create } from "zustand";
import { reasonOf } from "./reason";
import { server } from "./server";

type Threads = {
  /** What each workspace's conversations are grouped under. */
  byWorkspace: Record<string, { threads?: WorkspaceThread[]; problem?: string }>;
  load: (workspaceId: string) => Promise<void>;
  /** A branch is only shown with the thread. Nothing is switched to it. */
  create: (workspaceId: string, name: string, gitBranch?: string) => Promise<void>;
  rename: (thread: WorkspaceThread, name: string) => Promise<void>;
  archive: (thread: WorkspaceThread) => Promise<void>;
  remove: (thread: WorkspaceThread) => Promise<void>;
};

const makeId = () => `thr_${globalThis.crypto.randomUUID!().replace(/-/g, "").slice(0, 16)}`;

export const useThreads = create<Threads>((set, get) => {
  const change = (workspaceId: string, edit: (threads: WorkspaceThread[]) => WorkspaceThread[]) =>
    set(({ byWorkspace }) => ({ byWorkspace: { ...byWorkspace, [workspaceId]: { threads: edit(byWorkspace[workspaceId]?.threads ?? []) } } }));
  const threadsOf = (workspaceId: string) => get().byWorkspace[workspaceId]?.threads ?? [];
  const save = async (thread: WorkspaceThread, edit: { name?: string; archived?: boolean }) =>
    threadFromApi(
      await upsertWorkspaceThread(server, thread.workspaceId, {
        id: thread.id,
        name: thread.name,
        gitBranch: thread.gitBranch,
        worktreePath: thread.worktreePath,
        isDefault: thread.isDefault,
        expectedRevision: thread.revision,
        ...edit,
      }),
    );
  return {
    byWorkspace: {},
    load: async (workspaceId) => {
      try {
        const rows = await listWorkspaceThreads(server, workspaceId);
        change(workspaceId, () => rows.map(threadFromApi));
      } catch (reason) {
        // What was read before stays.
        set(({ byWorkspace }) => ({ byWorkspace: { ...byWorkspace, [workspaceId]: { ...byWorkspace[workspaceId], problem: reasonOf(reason) } } }));
      }
    },
    create: async (workspaceId, name, gitBranch) => {
      const saved = await upsertWorkspaceThread(server, workspaceId, { id: makeId(), name: threadName(threadsOf(workspaceId), name), gitBranch, expectedRevision: 0 });
      change(workspaceId, (threads) => [...threads, threadFromApi(saved)]);
    },
    rename: async (thread, name) => {
      const saved = await save(thread, { name: threadName(threadsOf(thread.workspaceId), name, thread.id) });
      change(thread.workspaceId, (threads) => threads.map((item) => (item.id === thread.id ? saved : item)));
    },
    archive: async (thread) => {
      await save(thread, { archived: true });
      change(thread.workspaceId, (threads) => threads.filter((item) => item.id !== thread.id));
    },
    remove: async (thread) => {
      await deleteWorkspaceThread(server, thread.workspaceId, thread.id);
      change(thread.workspaceId, (threads) => threads.filter((item) => item.id !== thread.id));
    },
  };
});
