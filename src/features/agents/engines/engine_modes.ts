import { useEffect, useMemo } from "react";
import { create } from "zustand";
import { listEngines, mistyEngine } from "./engines_api";

export type EngineModeKind = "asks" | "edits" | "plans" | "no_asking";

export interface EngineModeOption {
  id: string;
  label: string;
  kind: EngineModeKind;
  native?: string;
}

export type MistyModeId = "supervised" | "accept-edits" | "plan" | "full-access";

const mistyMode: Record<EngineModeKind, { id: MistyModeId; label: string }> = {
  asks: { id: "supervised", label: "Supervised" },
  edits: { id: "accept-edits", label: "Accept edits" },
  plans: { id: "plan", label: "Plan" },
  no_asking: { id: "full-access", label: "Full access" },
};

const kindOrder: EngineModeKind[] = ["asks", "edits", "plans", "no_asking"];

export function mistyModesOf(offered: readonly EngineModeOption[]): EngineModeOption[] {
  return kindOrder.flatMap((kind) => {
    const native = offered.find((mode) => mode.kind === kind);
    return native ? [{ ...mistyMode[kind], kind, native: native.native ?? native.id }] : [];
  });
}

const mistyModes: EngineModeOption[] = [
  { ...mistyMode.asks, kind: "asks", native: "ask" },
  { ...mistyMode.edits, kind: "edits", native: "auto" },
  { ...mistyMode.plans, kind: "plans", native: "plan" },
];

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

const mistyKinds: Record<string, EngineModeKind> = {
  supervised: "asks",
  "accept-edits": "edits",
  plan: "plans",
  "full-access": "no_asking",
};

const oldMistyKinds: Record<string, EngineModeKind> = {
  ask: "asks",
  manual: "asks",
  auto: "edits",
  plan: "plans",
  bypass: "no_asking",
};

export function savedModeKind(
  modes: readonly EngineModeOption[],
  saved: string | undefined,
): EngineModeKind | undefined {
  const value = saved?.trim() ?? "";
  if (!value) return undefined;
  if (mistyKinds[value]) return mistyKinds[value];
  if (oldMistyKinds[value]) return oldMistyKinds[value];
  return modes.find((mode) => mode.native === value)?.kind;
}

export function migrateSavedMode(
  modes: readonly EngineModeOption[],
  saved: string | undefined,
): MistyModeId | undefined {
  const kind = savedModeKind(modes, saved);
  return kind ? mistyMode[kind].id : undefined;
}

export function resolveEngineMode(
  modes: EngineModeOption[],
  saved: string | undefined,
  planning = false,
): EngineModeOption | undefined {
  if (!modes.length) return undefined;
  const of = (kind: EngineModeKind) => modes.find((mode) => mode.kind === kind);
  if (planning) {
    const plan = of("plans");
    if (plan) return plan;
  }
  const kind = savedModeKind(modes, saved);
  if (kind) return of(kind) ?? of("asks") ?? modes[0];
  return of("edits") ?? of("asks") ?? modes[0];
}

export function modeFromCommand(
  text: string,
  modes: readonly EngineModeOption[],
  current: EngineModeOption | undefined,
): EngineModeOption | null | undefined {
  const match = /^\/permissions(?:\s+(.*))?$/i.exec(text.trim());
  if (!match) return undefined;
  if (!modes.length) return null;
  const wanted = match[1]?.trim().toLowerCase() ?? "";
  if (!wanted) {
    const at = current ? modes.findIndex((mode) => mode.id === current.id) : -1;
    return modes[(at + 1) % modes.length] ?? null;
  }
  return (
    modes.find(
      (mode) =>
        mode.id === wanted ||
        mode.label.toLowerCase() === wanted ||
        mode.label.toLowerCase().replace(/\s+/g, "-") === wanted,
    ) ?? null
  );
}
