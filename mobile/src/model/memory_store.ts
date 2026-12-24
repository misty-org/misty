import { createMemoryFilesApi, type MoveMemoryFileInput, type WriteMemoryFileInput } from "@misty/work/memory/memory_files_api";
import type { MemoryFileRecord, MemoryFileVersionRecord, MemorySearchHit } from "@misty/work/memory/memory_file_types";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { reasonOf } from "./reason";
import { keptOnPhone } from "./kept";
import { requirePresenceStepUp } from "./presence_lock";
import { ownerServer } from "./owner_server";

export const memoryFilesApi = createMemoryFilesApi(ownerServer);

type MemoryState = {
  files: MemoryFileRecord[];
  trashedFiles: MemoryFileRecord[];
  versionsByFile: Record<string, MemoryFileVersionRecord[]>;
  activeSpaceId: string;
  loaded: boolean;
  problem?: string;
  setActiveSpaceId: (spaceId: string) => void;
  load: (spaceId?: string) => Promise<void>;
  loadTrash: () => Promise<void>;
  readFile: (fileId: string) => Promise<MemoryFileRecord>;
  loadVersions: (fileId: string) => Promise<MemoryFileVersionRecord[]>;
  search: (query: string, spaceId?: string) => Promise<MemorySearchHit[]>;
  writeFile: (input: WriteMemoryFileInput) => Promise<MemoryFileRecord>;
  moveFile: (fileId: string, input: MoveMemoryFileInput) => Promise<MemoryFileRecord>;
  /** Marks the current version as reviewed by the owner ("I checked this"). */
  checkFile: (fileId: string, expectedVersion: number) => Promise<MemoryFileRecord>;
  /** Version-pinned Public toggle requiring Face ID / passcode before exposing to teammates. */
  setPublic: (fileId: string, isPublic: boolean, expectedVersion: number) => Promise<MemoryFileRecord>;
  /** Restores an earlier version by writing its content pinned to the current version. */
  restoreVersion: (file: MemoryFileRecord, target: MemoryFileVersionRecord) => Promise<MemoryFileRecord>;
  makeFolderAllPrivate: (spaceId: string, prefix?: string) => Promise<number>;
  trashFile: (fileId: string, expectedVersion: number) => Promise<void>;
  /** Brings a file back, always as private. */
  restoreFromTrash: (file: MemoryFileRecord) => Promise<MemoryFileRecord>;
  emptyTrash: (spaceId?: string) => Promise<number>;
};

function upsertFile(list: readonly MemoryFileRecord[], saved: MemoryFileRecord): MemoryFileRecord[] {
  const without = list.filter((item) => item.id !== saved.id);
  return [saved, ...without];
}

/** Unified Memory as Files store, persisted on phone for offline read-only browsing. */
export const useMemory = create<MemoryState>()(
  persist(
    (set, get) => ({
      files: [],
      trashedFiles: [],
      versionsByFile: {},
      activeSpaceId: "",
      loaded: false,
      problem: undefined,

      setActiveSpaceId: (activeSpaceId) => set({ activeSpaceId }),

      load: async (spaceId) => {
        try {
          const all = await memoryFilesApi.list({
            ...(spaceId ? { spaceId } : {}),
            includeTeammates: true,
            includeTrash: true,
          });
          const active = all.filter((file) => !file.trashed_at);
          const trashed = all.filter((file) => Boolean(file.trashed_at));
          set((state) => ({
            files: spaceId
              ? [...state.files.filter((file) => file.space_id !== spaceId), ...active]
              : active,
            trashedFiles: spaceId
              ? [...state.trashedFiles.filter((file) => file.space_id !== spaceId), ...trashed]
              : trashed,
            loaded: true,
            problem: undefined,
          }));
        } catch (reason) {
          set({ problem: reasonOf(reason) });
        }
      },

      loadTrash: async () => {
        try {
          const all = await memoryFilesApi.list({ includeTeammates: false, includeTrash: true });
          set({
            trashedFiles: all.filter((file) => Boolean(file.trashed_at)),
            problem: undefined,
          });
        } catch (reason) {
          set({ problem: reasonOf(reason) });
        }
      },

      readFile: async (fileId) => {
        const file = await memoryFilesApi.get(fileId);
        set((state) => ({
          files: !file.trashed_at ? upsertFile(state.files, file) : state.files.filter((item) => item.id !== file.id),
          trashedFiles: file.trashed_at ? upsertFile(state.trashedFiles, file) : state.trashedFiles.filter((item) => item.id !== file.id),
        }));
        return file;
      },

      loadVersions: async (fileId) => {
        const versions = await memoryFilesApi.versions(fileId);
        set((state) => ({
          versionsByFile: { ...state.versionsByFile, [fileId]: versions },
        }));
        return versions;
      },

      search: (query, spaceId) =>
        memoryFilesApi.search({ query, spaceId, includeTeammates: true, limit: 30 }),

      writeFile: async (input) => {
        const saved = await memoryFilesApi.write(input);
        set((state) => ({
          files: upsertFile(state.files, saved),
          problem: undefined,
        }));
        return saved;
      },

      moveFile: async (fileId, input) => {
        const moved = await memoryFilesApi.move(fileId, input);
        set((state) => ({
          files: upsertFile(state.files, moved),
          problem: undefined,
        }));
        return moved;
      },

      checkFile: async (fileId, expectedVersion) => {
        const checked = await memoryFilesApi.check(fileId, expectedVersion);
        set((state) => ({
          files: upsertFile(state.files, checked),
          problem: undefined,
        }));
        return checked;
      },

      setPublic: async (fileId, isPublic, expectedVersion) => {
        if (isPublic) {
          await requirePresenceStepUp("Make this memory file visible to teammates in its Space");
        }
        const updated = await memoryFilesApi.setPublic(fileId, {
          is_public: isPublic,
          expected_version: expectedVersion,
        });
        set((state) => ({
          files: upsertFile(state.files, updated),
          problem: undefined,
        }));
        return updated;
      },

      restoreVersion: async (file, target) => {
        if (!file.space_id) {
          throw new Error("Move this file into a Space before restoring an earlier version.");
        }
        const saved = await memoryFilesApi.write({
          space_id: file.space_id,
          path: file.path,
          content: target.content,
          expected_version: file.version,
          origin: "you",
          source_detail: `Restored version ${target.version}`,
        });
        set((state) => ({
          files: upsertFile(state.files, saved),
          problem: undefined,
        }));
        return saved;
      },

      makeFolderAllPrivate: async (spaceId, prefix) => {
        const { updated } = await memoryFilesApi.makeFolderAllPrivate(spaceId, prefix);
        await get().load(spaceId);
        return updated;
      },

      trashFile: async (fileId, expectedVersion) => {
        const trashed = await memoryFilesApi.trash(fileId, expectedVersion);
        set((state) => ({
          files: state.files.filter((item) => item.id !== fileId),
          trashedFiles: upsertFile(state.trashedFiles, trashed),
          problem: undefined,
        }));
      },

      restoreFromTrash: async (file) => {
        const restored = await memoryFilesApi.restore(file.id, file.version);
        set((state) => ({
          trashedFiles: state.trashedFiles.filter((item) => item.id !== file.id),
          files: upsertFile(state.files, restored),
          problem: undefined,
        }));
        return restored;
      },

      emptyTrash: async (spaceId) => {
        const { deleted } = await memoryFilesApi.emptyTrash(spaceId);
        set((state) => ({
          trashedFiles: spaceId
            ? state.trashedFiles.filter((item) => item.space_id !== spaceId)
            : [],
          problem: undefined,
        }));
        return deleted;
      },
    }),
    {
      name: "memory-files",
      storage: keptOnPhone(),
      partialize: ({ files, trashedFiles, activeSpaceId }) => ({
        files,
        trashedFiles,
        activeSpaceId,
      }),
      version: 1,
      // Kept files from before had fields the server leaves out missing, so they are asked again.
      migrate: () => ({}) as MemoryState,
    },
  ),
);
