// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import { createContext, useContext } from "react";
import { create, useStore } from "zustand";
import { errorText } from "@/features/agents/context-panel/project_api";
import { filesAPI, type FileContent } from "./files_api";

export { fileName, joinPath } from "./paths";

interface OpenFileState {
  path: string;
  content: FileContent | null;
  loading: boolean;
  error: string | null;
  loadNonce: number;
}

export interface FilesStore {
  openFiles: string[];
  fileStates: Record<string, OpenFileState>;
  activeFilePath: string | null;
  dirtyPaths: Record<string, true>;
  openFile(path: string, verified?: FileContent): Promise<void>;
  saveFile(path: string, content: string): Promise<string>;
  activateFile(path: string | null): void;
  reloadFile(path: string): Promise<void>;
  closeFile(path: string): void;
  setFileDirty(path: string, dirty: boolean): void;
}

const emptyFile = (path: string): OpenFileState => ({
  path,
  content: null,
  loading: false,
  error: null,
  loadNonce: 0,
});

export const createFilesStore = () =>
  create<FilesStore>((set, get) => ({
    openFiles: [],
    fileStates: {},
    activeFilePath: null,
    dirtyPaths: {},

    openFile: async (path, verified) => {
      const known = get().fileStates[path];
      // A turn handoff already read the exact live file under its native scope.
      // Commit that result without another, less restricted read or replacing a draft.
      if (verified) {
        const { dirtyPaths, activeFilePath } = get();
        if (
          known?.loading ||
          (activeFilePath && activeFilePath !== path && dirtyPaths[activeFilePath])
        )
          return;
        if (dirtyPaths[path]) return;
        const file = {
          ...emptyFile(path),
          content: verified,
          loadNonce: (known?.loadNonce ?? 0) + 1,
        };
        set((state) => ({
          activeFilePath: path,
          openFiles: known ? state.openFiles : [...state.openFiles, path],
          fileStates: { ...state.fileStates, [path]: file },
        }));
        return;
      }
      if (known) {
        set({ activeFilePath: path });
        if (!known.content && !known.loading) await get().reloadFile(path);
        return;
      }
      set((state) => ({
        openFiles: [...state.openFiles, path],
        fileStates: { ...state.fileStates, [path]: { ...emptyFile(path), loading: true } },
        activeFilePath: path,
      }));
      await get().reloadFile(path);
    },

    saveFile: async (path, content) => {
      const entry = get().fileStates[path];
      if (!entry?.content || entry.content.kind !== "text" || entry.content.truncated) {
        throw new Error("This file can't be edited here.");
      }
      await filesAPI.writeFile(path, content);
      set((state) => {
        const current = state.fileStates[path];
        if (!current?.content) return state;
        return {
          fileStates: {
            ...state.fileStates,
            [path]: { ...current, content: { ...current.content, text: content } },
          },
        };
      });
      return content;
    },

    activateFile: (path) => {
      if (path === null) {
        set({ activeFilePath: null });
        return;
      }
      const known = get().fileStates[path];
      if (!known) return;
      set({ activeFilePath: path });
      if (!known.content && !known.loading) void get().reloadFile(path);
    },

    reloadFile: async (path) => {
      if (!get().fileStates[path]) return;
      set((state) => {
        const current = state.fileStates[path];
        if (!current) return state;
        return {
          fileStates: { ...state.fileStates, [path]: { ...current, loading: true, error: null } },
        };
      });
      try {
        const content = await filesAPI.readFile(path);
        set((state) => {
          const current = state.fileStates[path];
          if (!current) return state;
          return {
            fileStates: {
              ...state.fileStates,
              [path]: { ...current, content, loading: false, loadNonce: current.loadNonce + 1 },
            },
          };
        });
      } catch (error) {
        const message = errorText(error);
        set((state) => {
          const current = state.fileStates[path];
          if (!current) return state;
          return {
            fileStates: {
              ...state.fileStates,
              [path]: { ...current, loading: false, error: message },
            },
          };
        });
      }
    },

    closeFile: (path) =>
      set((state) => {
        if (!state.fileStates[path]) return state;
        const openFiles = state.openFiles.filter((open) => open !== path);
        const fileStates = { ...state.fileStates };
        delete fileStates[path];
        const dirtyPaths = { ...state.dirtyPaths };
        delete dirtyPaths[path];
        let activeFilePath = state.activeFilePath;
        if (activeFilePath === path) {
          const index = state.openFiles.indexOf(path);
          activeFilePath = openFiles[Math.min(index, openFiles.length - 1)] ?? null;
        }
        return { openFiles, fileStates, dirtyPaths, activeFilePath };
      }),

    setFileDirty: (path, dirty) =>
      set((state) => {
        if (dirty === !!state.dirtyPaths[path]) return state;
        const dirtyPaths = { ...state.dirtyPaths };
        if (dirty) dirtyPaths[path] = true;
        else delete dirtyPaths[path];
        return { dirtyPaths };
      }),
  }));

const defaultFilesStore = createFilesStore();
export const FilesStoreContext = createContext(defaultFilesStore);

export const useFilesStore = Object.assign(
  function useFilesStore<T>(select: (state: FilesStore) => T): T {
    return useStore(useContext(FilesStoreContext), select);
  },
  {
    getState: defaultFilesStore.getState,
    setState: defaultFilesStore.setState,
    subscribe: defaultFilesStore.subscribe,
  },
);

export function useFilesStoreApi() {
  return useContext(FilesStoreContext);
}
