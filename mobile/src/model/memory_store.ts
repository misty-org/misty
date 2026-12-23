import { createMemoryApi, deleteMemory, listMemory, saveMemory, type MemoryEntry } from "@misty/work/memory/memory_api";
import { create } from "zustand";
import { reasonOf } from "./asked";
import { useChats } from "./chat_store";
import { server } from "./server";

const api = createMemoryApi(server);

type MemoryState = {
  /** Left out until the server answered once. */
  entries?: MemoryEntry[];
  problem?: string;
  load: () => Promise<void>;
  save: (text: { title: string; body: string; spaceId?: string }, before?: MemoryEntry) => Promise<void>;
  remove: (entry: MemoryEntry) => Promise<void>;
};

/** What the owner's agents remember. The server keeps it, so no computer has to be awake. */
export const useMemory = create<MemoryState>((set) => ({
  load: async () => {
    try {
      const entries = await listMemory(api, useChats.getState().spaces.map((space) => space.id));
      set({ entries, problem: undefined });
    } catch (reason) {
      set({ problem: reasonOf(reason) });
    }
  },
  save: async (text, before) => {
    const saved = await saveMemory(api, text, before);
    // A Space keeps a corrected version as a new one.
    set(({ entries = [] }) => ({ entries: [saved, ...entries.filter(({ item }) => item.id !== saved.item.id && item.id !== before?.item.id)] }));
  },
  remove: async (entry) => {
    await deleteMemory(api, entry);
    set(({ entries }) => ({ entries: entries?.filter(({ item }) => item.id !== entry.item.id) }));
  },
}));
