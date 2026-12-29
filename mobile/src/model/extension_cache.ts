import type { ExtensionRequests } from "@misty/work/extensions/extension_requests";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "./kept";

export type ExtensionsSnapshot = ExtensionRequests["extensions.list"]["answer"] & {
  savedAt: number;
};

type ExtensionCacheState = {
  /** Last fetched skills, MCP servers, Bots and repos per computer for offline read-only viewing. */
  byComputer: Record<string, ExtensionsSnapshot>;
  save: (computerId: string, snapshot: ExtensionRequests["extensions.list"]["answer"], savedAt?: number) => void;
  forgetComputer: (computerId: string) => void;
};

export const useExtensionCache = create<ExtensionCacheState>()(
  persist(
    (set) => ({
      byComputer: {},
      save: (computerId, snapshot, savedAt = Date.now()) => {
        if (!computerId) return;
        set((state) => ({
          byComputer: {
            ...state.byComputer,
            [computerId]: { ...snapshot, savedAt },
          },
        }));
      },
      forgetComputer: (computerId) =>
        set((state) => {
          if (!(computerId in state.byComputer)) return state;
          const { [computerId]: _, ...rest } = state.byComputer;
          return { byComputer: rest };
        }),
    }),
    {
      name: "extensions-cache",
      storage: keptOnPhone(),
      partialize: ({ byComputer }) => ({ byComputer }),
    },
  ),
);
