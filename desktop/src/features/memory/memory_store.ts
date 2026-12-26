import { create } from "zustand";
import type { MemoryFileRecord } from "@misty/work/memory/memory_file_types";
import type { MemoryGraphData } from "@misty/work/memory/memory_types";
import { errorText } from "@/shared/lib/format";
import { memoryAPI, memoryFilesAPI } from "./memory_api";

interface MemoryState {
  spaceId: string;
  data: MemoryGraphData | null;
  problem: string;
  /** Goes up with each read, so an open memory is read again with it. */
  round: number;
  /** The person's own how-tos from Spaces they left, which go away unless they are moved. */
  left: MemoryFileRecord[];
  open(spaceId: string): Promise<void>;
  load(): Promise<void>;
}

export const useMemory = create<MemoryState>((set, get) => ({
  spaceId: "",
  data: null,
  problem: "",
  round: 0,
  left: [],
  open: async (spaceId) => {
    if (spaceId !== get().spaceId) set({ spaceId, data: null, problem: "" });
    void memoryFilesAPI.list({ onlyDeparted: true, includeTeammates: false }).then(
      (files) => set({ left: files.filter((file) => !file.trashed_at) }),
      () => undefined,
    );
    await get().load();
  },
  load: async () => {
    const { spaceId } = get();
    if (!spaceId) return;
    try {
      const data = await memoryAPI.graph(spaceId);
      if (get().spaceId === spaceId) set({ data, problem: "", round: get().round + 1 });
    } catch (reason) {
      if (get().spaceId === spaceId) set({ problem: errorText(reason) });
    }
  },
}));
