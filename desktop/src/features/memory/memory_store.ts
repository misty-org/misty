import { create } from "zustand";
import type {
  MemoryFileRecord,
  MemoryFileVersionRecord,
  MemorySearchHit,
} from "@misty/work/memory/memory_file_types";
import {
  memoryFilesAPI,
  type MoveMemoryFileInput,
  type WriteMemoryFileInput,
} from "./api/memory_files";
import { errorText } from "@/shared/lib/format";

interface MemoryStoreState {
  activeSpaceId: string;
  files: MemoryFileRecord[];
  selectedFileId: string | null;
  highlightedNodeId: string | null;
  zoomedNodeId: string | null;
  versionsByFileId: Record<string, MemoryFileVersionRecord[]>;
  versionsLoadingId: string | null;
  searchQuery: string;
  searchHits: MemorySearchHit[];
  searching: boolean;
  loading: boolean;
  mutating: boolean;
  error: string;
  load: (preferredSpaceId?: string) => Promise<void>;
  setActiveSpace: (spaceId: string) => void;
  setZoomedNode: (nodeId: string | null) => void;
  selectFile: (fileId: string | null) => void;
  loadVersions: (fileId: string) => Promise<void>;
  search: (query: string) => Promise<void>;
  jumpToSearchHit: (hit: MemorySearchHit) => void;
  saveFile: (input: WriteMemoryFileInput) => Promise<MemoryFileRecord>;
  moveFile: (fileId: string, input: MoveMemoryFileInput) => Promise<MemoryFileRecord>;
  checkFile: (fileId: string, expectedVersion: number) => Promise<MemoryFileRecord>;
  setPublic: (
    fileId: string,
    isPublic: boolean,
    expectedVersion: number,
  ) => Promise<MemoryFileRecord>;
  makeFolderAllPrivate: (spaceId: string, prefix?: string) => Promise<number>;
  trashFile: (fileId: string, expectedVersion: number) => Promise<MemoryFileRecord>;
  restoreFile: (fileId: string, expectedVersion: number) => Promise<MemoryFileRecord>;
  emptyTrash: (spaceId?: string) => Promise<number>;
  undoToVersion: (
    file: MemoryFileRecord,
    target: MemoryFileVersionRecord,
  ) => Promise<MemoryFileRecord>;
  reset: () => void;
}

function upsertFile(
  files: readonly MemoryFileRecord[],
  updated: MemoryFileRecord,
): MemoryFileRecord[] {
  const exists = files.some((item) => item.id === updated.id);
  return exists
    ? files.map((item) => (item.id === updated.id ? updated : item))
    : [...files, updated];
}

let searchSequence = 0;

export const useMemoryStore = create<MemoryStoreState>((set, get) => ({
  activeSpaceId: "",
  files: [],
  selectedFileId: null,
  highlightedNodeId: null,
  zoomedNodeId: null,
  versionsByFileId: {},
  versionsLoadingId: null,
  searchQuery: "",
  searchHits: [],
  searching: false,
  loading: false,
  mutating: false,
  error: "",

  load: async (preferredSpaceId) => {
    set({ loading: true, error: "" });
    try {
      const files = await memoryFilesAPI.list({
        includeTeammates: true,
        includeTrash: true,
      });
      set((state) => ({
        files,
        loading: false,
        activeSpaceId: state.activeSpaceId || preferredSpaceId || files[0]?.space_id || "",
      }));
      const selectedId = get().selectedFileId;
      if (selectedId && files.some((file) => file.id === selectedId && !file.trashed_at)) {
        void get().loadVersions(selectedId);
      }
    } catch (reason) {
      set({ loading: false, error: errorText(reason) });
    }
  },

  setActiveSpace: (spaceId) =>
    set({
      activeSpaceId: spaceId,
      zoomedNodeId: null,
      highlightedNodeId: null,
    }),

  setZoomedNode: (nodeId) => set({ zoomedNodeId: nodeId }),

  selectFile: (fileId) => {
    set({
      selectedFileId: fileId,
      highlightedNodeId: fileId ? `file:${fileId}` : null,
    });
    if (fileId) void get().loadVersions(fileId);
  },

  loadVersions: async (fileId) => {
    set({ versionsLoadingId: fileId });
    try {
      const versions = await memoryFilesAPI.versions(fileId);
      set((state) => ({
        versionsByFileId: {
          ...state.versionsByFileId,
          [fileId]: versions.slice(0, 20),
        },
        versionsLoadingId: state.versionsLoadingId === fileId ? null : state.versionsLoadingId,
      }));
    } catch {
      set((state) => ({
        versionsLoadingId: state.versionsLoadingId === fileId ? null : state.versionsLoadingId,
      }));
    }
  },

  search: async (query) => {
    const seq = ++searchSequence;
    const trimmed = query.trim();
    if (!trimmed) {
      set({ searchQuery: query, searchHits: [], searching: false });
      return;
    }
    set({ searchQuery: query, searching: true });
    try {
      const hits = await memoryFilesAPI.search({
        query: trimmed,
        includeTeammates: true,
        limit: 30,
      });
      if (seq !== searchSequence) return;
      set({ searchHits: hits, searching: false });
    } catch {
      if (seq !== searchSequence) return;
      set({ searchHits: [], searching: false });
    }
  },

  jumpToSearchHit: (hit) => {
    const targetSpace = hit.space_id ?? "departed";
    set({
      activeSpaceId: targetSpace,
      selectedFileId: hit.id,
      highlightedNodeId: `file:${hit.id}`,
      zoomedNodeId: null,
      searchQuery: "",
      searchHits: [],
    });
    void get().loadVersions(hit.id);
  },

  saveFile: async (input) => {
    set({ mutating: true });
    try {
      const saved = await memoryFilesAPI.write(input);
      set((state) => ({
        files: upsertFile(state.files, saved),
        selectedFileId: saved.id,
        highlightedNodeId: `file:${saved.id}`,
        activeSpaceId: saved.space_id ?? state.activeSpaceId,
      }));
      void get().loadVersions(saved.id);
      return saved;
    } finally {
      set({ mutating: false });
    }
  },

  moveFile: async (fileId, input) => {
    set({ mutating: true });
    try {
      const moved = await memoryFilesAPI.move(fileId, input);
      set((state) => ({
        files: upsertFile(state.files, moved),
        activeSpaceId: moved.space_id ?? state.activeSpaceId,
      }));
      void get().loadVersions(moved.id);
      return moved;
    } finally {
      set({ mutating: false });
    }
  },

  checkFile: async (fileId, expectedVersion) => {
    set({ mutating: true });
    try {
      const checked = await memoryFilesAPI.check(fileId, expectedVersion);
      set((state) => ({ files: upsertFile(state.files, checked) }));
      return checked;
    } finally {
      set({ mutating: false });
    }
  },

  setPublic: async (fileId, isPublic, expectedVersion) => {
    set({ mutating: true });
    try {
      const updated = await memoryFilesAPI.setPublic(fileId, {
        is_public: isPublic,
        expected_version: expectedVersion,
      });
      set((state) => ({ files: upsertFile(state.files, updated) }));
      return updated;
    } finally {
      set({ mutating: false });
    }
  },

  makeFolderAllPrivate: async (spaceId, prefix) => {
    set({ mutating: true });
    try {
      const { updated } = await memoryFilesAPI.makeFolderAllPrivate(spaceId, prefix);
      await get().load(spaceId);
      return updated;
    } finally {
      set({ mutating: false });
    }
  },

  trashFile: async (fileId, expectedVersion) => {
    set({ mutating: true });
    try {
      const trashed = await memoryFilesAPI.trash(fileId, expectedVersion);
      set((state) => ({
        files: upsertFile(state.files, trashed),
        selectedFileId: state.selectedFileId === fileId ? null : state.selectedFileId,
      }));
      return trashed;
    } finally {
      set({ mutating: false });
    }
  },

  restoreFile: async (fileId, expectedVersion) => {
    set({ mutating: true });
    try {
      const restored = await memoryFilesAPI.restore(fileId, expectedVersion);
      set((state) => ({
        files: upsertFile(state.files, restored),
        selectedFileId: restored.id,
      }));
      void get().loadVersions(restored.id);
      return restored;
    } finally {
      set({ mutating: false });
    }
  },

  emptyTrash: async (spaceId) => {
    set({ mutating: true });
    try {
      const { deleted } = await memoryFilesAPI.emptyTrash(spaceId);
      set((state) => ({
        files: state.files.filter(
          (file) => file.trashed_at === null || (spaceId ? file.space_id !== spaceId : false),
        ),
      }));
      return deleted;
    } finally {
      set({ mutating: false });
    }
  },

  undoToVersion: async (file, target) => {
    if (!file.space_id) {
      throw new Error("Move this file into a Space before restoring an earlier version.");
    }
    return get().saveFile({
      space_id: file.space_id,
      path: file.path,
      content: target.content,
      expected_version: file.version,
      origin: "you",
      source_detail: `Restored version ${target.version}`,
    });
  },

  reset: () => {
    searchSequence++;
    set({
      activeSpaceId: "",
      files: [],
      selectedFileId: null,
      highlightedNodeId: null,
      zoomedNodeId: null,
      versionsByFileId: {},
      versionsLoadingId: null,
      searchQuery: "",
      searchHits: [],
      searching: false,
      loading: false,
      mutating: false,
      error: "",
    });
  },
}));
