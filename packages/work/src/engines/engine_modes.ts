export type EngineModeKind = "asks" | "edits" | "auto" | "plans" | "no_asking";

export interface EngineModeOption {
  id: string;
  label: string;
  kind: EngineModeKind;
  native?: string;
  experimental?: boolean;
}

export type MistyModeId = "supervised" | "accept-edits" | "auto_judge" | "plan" | "full-access";

const mistyMode: Record<
  EngineModeKind,
  { id: MistyModeId; label: string; experimental?: boolean }
> = {
  asks: { id: "supervised", label: "Supervised" },
  edits: { id: "accept-edits", label: "Accept edits" },
  auto: { id: "auto_judge", label: "Auto (judge)", experimental: true },
  plans: { id: "plan", label: "Plan" },
  no_asking: { id: "full-access", label: "Full access" },
};

const kindOrder: EngineModeKind[] = ["asks", "edits", "plans", "no_asking", "auto"];

/** An agent's own modes under the names Misty uses for every agent. */
export function mistyModesOf(offered: readonly EngineModeOption[]): EngineModeOption[] {
  return kindOrder.flatMap((kind) => {
    const native = offered.find((mode) => mode.kind === kind);
    return native ? [{ ...mistyMode[kind], kind, native: native.native ?? native.id }] : [];
  });
}

/** What Misty's own agent offers. */
export const mistyModes: EngineModeOption[] = [
  { ...mistyMode.asks, kind: "asks", native: "ask" },
  { ...mistyMode.edits, kind: "edits", native: "auto" },
  { ...mistyMode.plans, kind: "plans", native: "plan" },
  { ...mistyMode.auto, kind: "auto", native: "auto_judge" },
];

const mistyKinds: Record<string, EngineModeKind> = {
  supervised: "asks",
  "accept-edits": "edits",
  auto_judge: "auto",
  "auto-judge": "auto",
  judge: "auto",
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
