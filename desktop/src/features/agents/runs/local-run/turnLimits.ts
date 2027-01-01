import { useSettingsStore } from "@features/settings";
import { resolveNestedWorkerMaxDepth } from "./workerLimits";

export function workerLimit() {
  const agent = useSettingsStore.getState().settings?.document.agent as
    | Record<string, unknown>
    | undefined;
  return resolveNestedWorkerMaxDepth(agent?.nested_worker_max_depth);
}

export interface TurnLimits {
  caps?: { turnTokens?: number; turnCostUsd?: number };
  resumeAfterLimit: boolean;
  maxResumeWaitMs?: number;
}

const positive = (value: unknown) =>
  typeof value === "number" && Number.isFinite(value) && value > 0 ? value : undefined;

export function turnLimits(engine: string): TurnLimits {
  const document = useSettingsStore.getState().settings?.document as
    | Record<string, Record<string, unknown> | undefined>
    | undefined;
  const agent = document?.agent ?? {};
  const counts = engine === "claude" || engine === "codex";
  const tokens = counts ? positive(agent.turn_token_cap) : undefined;
  const cost = engine === "claude" ? positive(agent.turn_cost_cap_usd) : undefined;
  const maxWait = positive(agent.max_resume_wait_ms);
  return {
    caps:
      tokens || cost
        ? {
            ...(tokens ? { turnTokens: Math.round(tokens) } : {}),
            ...(cost ? { turnCostUsd: cost } : {}),
          }
        : undefined,
    resumeAfterLimit: agent.resume_after_limit === true,
    maxResumeWaitMs: maxWait ? Math.round(maxWait) : undefined,
  };
}
