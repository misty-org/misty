import { useEffect, useMemo } from "react";
import { create } from "zustand";
import { mistyEngine } from "@misty/agent-kit/engines/engineModels";
import {
  mistyModes,
  mistyModesOf,
  type EngineModeOption,
} from "@misty/agent-kit/engines/engineModes";
import { listEngines } from "./enginesApi";

interface EngineModesStore {
  byEngine: Record<string, EngineModeOption[]>;
  loaded: boolean;
  load(): Promise<void>;
}

let pending: Promise<void> | null = null;

export const useEngineModeStore = create<EngineModesStore>((set) => ({
  byEngine: {},
  loaded: false,
  load() {
    pending ??= listEngines()
      .then((engines) => {
        const byEngine: Record<string, EngineModeOption[]> = {};
        for (const engine of engines) byEngine[engine.id] = engine.modes ?? [];
        set({ byEngine, loaded: true });
      })
      .catch(() => {
        pending = null;
      });
    return pending;
  },
}));

const isMisty = (engine: string | undefined) => !engine || engine === mistyEngine;

export function useEngineModes(engine: string | undefined): EngineModeOption[] {
  const misty = isMisty(engine);
  const native = useEngineModeStore((s) => (misty ? undefined : s.byEngine[engine ?? ""]));
  useEffect(() => {
    if (!misty) void useEngineModeStore.getState().load();
  }, [misty]);
  return useMemo(() => (misty ? mistyModes : mistyModesOf(native ?? [])), [misty, native]);
}

export async function engineModesFor(engine: string | undefined) {
  if (isMisty(engine)) return mistyModes;
  await useEngineModeStore.getState().load();
  return mistyModesOf(useEngineModeStore.getState().byEngine[engine ?? ""] ?? []);
}
