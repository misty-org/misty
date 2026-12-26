import { createMemoryApi } from "@misty/work/memory/memory_api";
import type { MemoryFileRecord } from "@misty/work/memory/memory_file_types";
import { createMemoryFilesApi } from "@misty/work/memory/memory_files_api";
import type { MemoryGraphData } from "@misty/work/memory/memory_types";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "./kept";
import { ownerServer } from "./owner_server";
import { requirePresenceStepUp } from "./presence_lock";
import { reasonOf } from "./reason";

export const memoryApi = createMemoryApi(ownerServer);
/** How-tos are kept as Markdown files. */
export const memoryFilesApi = createMemoryFilesApi(ownerServer);

type Told = { message: string; tone?: "error"; undo?: () => Promise<unknown> };

type MemoryState = {
  spaceId: string;
  data: MemoryGraphData | null;
  /** How-tos of Spaces I left, which go away unless they are moved. */
  left: MemoryFileRecord[];
  loaded: boolean;
  problem?: string;
  /** What just happened, with a way back. */
  told?: Told;
  open: (spaceId: string) => Promise<void>;
  load: () => Promise<void>;
  tell: (told?: Told) => void;
  /** Runs a change, then reads the brain again. A failure is said. */
  change: (act: () => Promise<unknown>, told?: Told) => Promise<boolean>;
  /** Sharing asks for Face ID or the passcode first. */
  shareHowTo: (id: string, shared: boolean) => Promise<MemoryFileRecord>;
};

/** What agents remember in one Space. The last one opened stays on the phone to read offline. */
export const useMemory = create<MemoryState>()(
  persist(
    (set, get) => ({
      spaceId: "",
      data: null,
      left: [],
      loaded: false,

      open: async (spaceId) => {
        if (spaceId !== get().spaceId) set({ spaceId, data: null, loaded: false, problem: undefined });
        await get().load();
      },

      load: async () => {
        const { spaceId } = get();
        if (!spaceId) return;
        try {
          const [data, left] = await Promise.all([
            memoryApi.graph(spaceId),
            memoryFilesApi.list({ onlyDeparted: true, includeTeammates: false }),
          ]);
          if (get().spaceId === spaceId) set({ data, left: left.filter((file) => !file.trashed_at), loaded: true, problem: undefined });
        } catch (reason) {
          if (get().spaceId === spaceId) set({ problem: reasonOf(reason) });
        }
      },

      tell: (told) => set({ told }),

      change: async (act, told) => {
        try {
          await act();
        } catch (reason) {
          set({ told: { message: reasonOf(reason), tone: "error" } });
          return false;
        }
        if (told) set({ told });
        await get().load();
        return true;
      },

      shareHowTo: async (id, shared) => {
        if (shared) await requirePresenceStepUp("Share this how-to with everyone in its Space");
        const { version } = await memoryFilesApi.get(id);
        return memoryFilesApi.setPublic(id, { is_public: shared, expected_version: version });
      },
    }),
    {
      name: "memory-files",
      storage: keptOnPhone(),
      partialize: ({ spaceId, data }) => ({ spaceId, data }),
      version: 2,
      // Before this, the phone kept files in folders. They are read again as how-tos.
      migrate: () => ({}) as MemoryState,
    },
  ),
);
