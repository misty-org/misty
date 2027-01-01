import type { BotApprovalQuestion } from "@misty/agent-kit/bots/botJobTypes";
import type { TrustedDeviceRecord } from "@misty/core/devices/deviceTrustTypes";
import {
  agentIdOf,
  ENGINE_NAMES,
  engineName,
  hasChat,
  OFFERED_ENGINES,
} from "@misty/agent-kit/engines/engineNames";

export type AgentChoiceOption = {
  id: string;
  name: string;
};

const START_AGENT_ACTIONS = new Set(["agents.start", "helpers.start"]);

/** Whether a pending approval question is asking to start one or more agents. */
export function isStartAgentQuestion(
  question: Pick<BotApprovalQuestion, "action" | "kind">,
): boolean {
  return question.kind === "approval" && START_AGENT_ACTIONS.has(question.action);
}

const nameEntries = Object.entries(ENGINE_NAMES) as [string, string][];

function engineFromText(raw: unknown): string | undefined {
  if (typeof raw !== "string") return undefined;
  const trimmed = raw.trim();
  if (!trimmed) return undefined;
  const direct = agentIdOf(trimmed);
  if (hasChat(direct)) return direct;
  const lower = trimmed.toLowerCase();
  for (const [id, label] of nameEntries) {
    const labelLower = label.toLowerCase();
    if (lower === labelLower || lower.startsWith(`${labelLower} `)) return id;
  }
  return undefined;
}

/** Extracts the chosen agent engine ID from a start-agent approval question, if present. */
export function chosenEngineOfQuestion(
  question: Pick<BotApprovalQuestion, "action" | "kind" | "details">,
): string | undefined {
  if (!isStartAgentQuestion(question)) return undefined;
  const details = question.details ?? {};
  for (const key of ["engine_id", "engine", "agent"] as const) {
    const found = engineFromText(details[key]);
    if (found) return found;
  }
  if (Array.isArray(details.tasks)) {
    for (const task of details.tasks) {
      if (!task || typeof task !== "object") continue;
      const record = task as Record<string, unknown>;
      for (const key of ["agent", "engine", "engine_id"] as const) {
        const found = engineFromText(record[key]);
        if (found) return found;
      }
    }
  }
  // HelperPlan::details() keys each task by display name ("Claude Code", "Codex", "Claude Code 2").
  for (const key of Object.keys(details)) {
    const found = engineFromText(key);
    if (found) return found;
  }
  return undefined;
}

/** Ready chat agents reported on a computer via `useDeviceTrust` capabilities, plus the current choice. */
export function availableAgentsOnComputer(
  device: Pick<TrustedDeviceRecord, "capabilities"> | undefined,
  currentEngine?: string,
): AgentChoiceOption[] {
  const providers = device?.capabilities?.providers ?? {};
  const found = new Set<string>();
  for (const [rawId, state] of Object.entries(providers)) {
    if (!state?.installed || !state?.signed_in) continue;
    const id = agentIdOf(rawId);
    if (hasChat(id)) found.add(id);
  }
  const normalizedCurrent = currentEngine ? agentIdOf(currentEngine) : "";
  if (normalizedCurrent) found.add(normalizedCurrent);

  const rank = (id: string) => {
    const at = OFFERED_ENGINES.indexOf(id as (typeof OFFERED_ENGINES)[number]);
    return at >= 0 ? at : OFFERED_ENGINES.length;
  };
  return [...found]
    .sort((a, b) => rank(a) - rank(b) || a.localeCompare(b))
    .map((id) => ({ id, name: engineName(id) }));
}

/** Clear follow-up instruction asking the Bot or agent to run with a different chosen agent. */
export function changeAgentFollowUp(
  nextEngineId: string,
  context?: { title?: string; previousEngineId?: string },
): string {
  const next = engineName(nextEngineId);
  const prev = context?.previousEngineId ? engineName(context.previousEngineId) : "";
  if (context?.title) {
    return prev && prev !== next
      ? `For "${context.title}", use ${next} instead of ${prev}.`
      : `For "${context.title}", use ${next} instead.`;
  }
  return prev && prev !== next
    ? `Use ${next} instead of ${prev} for this task.`
    : `Use ${next} instead for this task.`;
}
