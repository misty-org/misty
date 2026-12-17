import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

export interface WorkflowCheckpoint {
  runId: string;
  stepId: string;
  branchId: string;
  outputHash: string;
  outputPreview: string;
  completedAt: number;
}

export type WorkflowTriggerKind =
  | "manual"
  | "schedule"
  | "on-turn-complete"
  | "on-branch-merge"
  | "on-file-change";

export interface WorkflowTrigger {
  kind: WorkflowTriggerKind;
  filter?: string;
  cron?: string;
}

export type WorkflowDynamicEffectKind =
  | "spawn-branch"
  | "retry-step"
  | "notify"
  | "checkpoint-pause";

export interface WorkflowDynamicEffect {
  kind: WorkflowDynamicEffectKind;
  targetStepId?: string;
  label?: string;
}

export interface TargetedStopResult {
  targetKind: "step" | "branch" | "subagent";
  targetId: string;
  outcome: "stopped" | "already-stopped" | "failed";
  error?: string;
}

type CheckpointMap = Record<string, WorkflowCheckpoint>;

const MAX_PREVIEW_CHARS = 4096;
const VALID_TRIGGER_KINDS = new Set<string>([
  "manual",
  "schedule",
  "on-turn-complete",
  "on-branch-merge",
  "on-file-change",
]);
const VALID_EFFECT_KINDS = new Set<string>([
  "spawn-branch",
  "retry-step",
  "notify",
  "checkpoint-pause",
]);

function keyOf(runId: string, stepId: string): string {
  return `${runId}:${stepId}`;
}

function normalizeCheckpoints(raw: unknown): CheckpointMap | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const out: CheckpointMap = {};
  for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
    if (!key || !value || typeof value !== "object") continue;
    const item = value as Partial<WorkflowCheckpoint>;
    if (
      typeof item.runId !== "string" ||
      !item.runId ||
      typeof item.stepId !== "string" ||
      !item.stepId ||
      typeof item.branchId !== "string" ||
      typeof item.outputHash !== "string" ||
      typeof item.outputPreview !== "string"
    ) {
      continue;
    }
    out[key] = {
      runId: item.runId,
      stepId: item.stepId,
      branchId: item.branchId,
      outputHash: item.outputHash,
      outputPreview: item.outputPreview.slice(0, MAX_PREVIEW_CHARS),
      completedAt:
        typeof item.completedAt === "number" && Number.isFinite(item.completedAt)
          ? item.completedAt
          : 0,
    };
  }
  return out;
}

const storage = createDeviceSettingMap<CheckpointMap>({
  scope: "shell.workflow-checkpoints.v1",
  normalize: normalizeCheckpoints,
});

export function saveWorkflowCheckpoint(
  scope: string,
  checkpoint: Omit<WorkflowCheckpoint, "completedAt"> & { completedAt?: number },
): void {
  if (!checkpoint.runId || !checkpoint.stepId) return;
  const key = keyOf(checkpoint.runId, checkpoint.stepId);
  storage.set(scope, (prev) => ({
    ...(prev ?? {}),
    [key]: {
      ...checkpoint,
      outputPreview: checkpoint.outputPreview.slice(0, MAX_PREVIEW_CHARS),
      completedAt: checkpoint.completedAt ?? Date.now(),
    },
  }));
}

export function getWorkflowCheckpoint(
  scope: string,
  runId: string,
  stepId: string,
): WorkflowCheckpoint | undefined {
  return storage.get(scope)?.[keyOf(runId, stepId)];
}

export function listWorkflowCheckpoints(scope: string, runId: string): WorkflowCheckpoint[] {
  return Object.values(storage.get(scope) ?? {})
    .filter((item) => item.runId === runId)
    .sort((a, b) => a.completedAt - b.completedAt);
}

const EMPTY_CHECKPOINTS: WorkflowCheckpoint[] = [];

export function useWorkflowCheckpoints(
  scope: string | undefined,
  runId: string | undefined,
): WorkflowCheckpoint[] {
  const map = storage.useEntry(scope);
  if (!map || !runId) return EMPTY_CHECKPOINTS;
  const list = Object.values(map)
    .filter((item) => item.runId === runId)
    .sort((a, b) => a.completedAt - b.completedAt);
  return list.length > 0 ? list : EMPTY_CHECKPOINTS;
}

export function clearWorkflowCheckpoints(scope: string, runId: string): void {
  storage.set(scope, (prev) => {
    if (!prev) return {};
    const next: CheckpointMap = {};
    for (const [key, value] of Object.entries(prev)) {
      if (value.runId !== runId) next[key] = value;
    }
    return next;
  });
}

export function isValidWorkflowTrigger(raw: unknown): raw is WorkflowTrigger {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return false;
  const item = raw as Partial<WorkflowTrigger>;
  if (typeof item.kind !== "string" || !VALID_TRIGGER_KINDS.has(item.kind)) return false;
  if (item.kind === "schedule" && (typeof item.cron !== "string" || !item.cron.trim())) {
    return false;
  }
  return true;
}

export function isValidWorkflowEffect(raw: unknown): raw is WorkflowDynamicEffect {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return false;
  const item = raw as Partial<WorkflowDynamicEffect>;
  return typeof item.kind === "string" && VALID_EFFECT_KINDS.has(item.kind);
}

export async function stopWorkflowTarget(input: {
  targetKind: "step" | "branch" | "subagent";
  targetId: string;
  stopFn: () => Promise<boolean>;
}): Promise<TargetedStopResult> {
  try {
    const stopped = await input.stopFn();
    return {
      targetKind: input.targetKind,
      targetId: input.targetId,
      outcome: stopped ? "stopped" : "already-stopped",
    };
  } catch (error) {
    return {
      targetKind: input.targetKind,
      targetId: input.targetId,
      outcome: "failed",
      error: error instanceof Error ? error.message : String(error),
    };
  }
}
