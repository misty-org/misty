import { agentAccountId } from "@/features/agents/run_events";
import {
  approvalDecisionsClear,
  approvalDecisionsList,
  autoPolicyAppendAllowRule,
  autoPolicyGet,
  autoPolicySaveConfig,
  autoPolicySavePersonal,
  autoPolicySaveRepo,
  type ApprovalDecisionEntry,
  type AutoJudgeConfig,
  type AutoPolicyDocument,
  type AutoPolicySnapshot,
  type BuiltinGuardrail,
  type ClaudeReviewer,
  type DecisionSource,
  type JudgeOption,
  type LoggedDecision,
  type RepoAutoPolicy,
} from "@/native/auto_policy";

export type {
  ApprovalDecisionEntry,
  AutoJudgeConfig,
  AutoPolicyDocument,
  AutoPolicySnapshot,
  BuiltinGuardrail,
  ClaudeReviewer,
  DecisionSource,
  JudgeOption,
  LoggedDecision,
  RepoAutoPolicy,
};

const POLICY_CHANGED_EVENT = "misty:auto-policy-changed";

export function notifyAutoPolicyChanged(): void {
  if (typeof window !== "undefined") {
    window.dispatchEvent(new Event(POLICY_CHANGED_EVENT));
  }
}

export function onAutoPolicyChanged(listener: () => void): () => void {
  if (typeof window === "undefined") return () => {};
  window.addEventListener(POLICY_CHANGED_EVENT, listener);
  return () => window.removeEventListener(POLICY_CHANGED_EVENT, listener);
}

export function loadAutoPolicySnapshot(repoFolder?: string | null): Promise<AutoPolicySnapshot> {
  return autoPolicyGet({ account: agentAccountId(), repoFolder });
}

export async function saveAutoJudgeConfig(config: AutoJudgeConfig): Promise<AutoJudgeConfig> {
  const saved = await autoPolicySaveConfig({ account: agentAccountId(), config });
  notifyAutoPolicyChanged();
  return saved;
}

export async function savePersonalAutoPolicy(
  policy: AutoPolicyDocument,
): Promise<AutoPolicyDocument> {
  const saved = await autoPolicySavePersonal({ account: agentAccountId(), policy });
  notifyAutoPolicyChanged();
  return saved;
}

export async function saveRepoAutoPolicy(
  repoFolder: string,
  policy: AutoPolicyDocument,
): Promise<RepoAutoPolicy> {
  const saved = await autoPolicySaveRepo({ account: agentAccountId(), repoFolder, policy });
  notifyAutoPolicyChanged();
  return saved;
}

export async function appendPersonalAllowRule(rule: string): Promise<AutoPolicyDocument> {
  const saved = await autoPolicyAppendAllowRule({ account: agentAccountId(), rule });
  notifyAutoPolicyChanged();
  return saved;
}

export function listApprovalDecisions(options?: {
  decision?: LoggedDecision | "all";
  query?: string;
  limit?: number;
}): Promise<ApprovalDecisionEntry[]> {
  return approvalDecisionsList({
    account: agentAccountId(),
    decision: options?.decision ?? null,
    query: options?.query ?? null,
    limit: options?.limit ?? 200,
  });
}

export function clearApprovalDecisions(): Promise<void> {
  return approvalDecisionsClear({ account: agentAccountId() });
}

export function folderBaseName(folder: string): string {
  const parts = folder.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? folder;
}

/**
 * Builds a concise, repo-scoped plain-language Always allow rule draft from a logged decision
 * so the user can review or narrow it before saving.
 */
export function draftAllowRuleFromDecision(entry: ApprovalDecisionEntry): string {
  const stripped = entry.summary
    .replace(new RegExp(`^${entry.tool.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}:\\s*`, "i"), "")
    .trim();
  const target = stripped || entry.tool;
  const repo = entry.folder ? folderBaseName(entry.folder) : "";
  if (repo && /^[a-z0-9._-]+$/i.test(repo)) {
    return `Allow \`${target}\` in repo ${repo}`;
  }
  return `Allow \`${target}\``;
}

export function linesToRules(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map((line) => line.replace(/^\s*[-*•]\s*/, "").trim())
    .filter(Boolean);
}

export function rulesToLines(rules: readonly string[]): string {
  return rules.join("\n");
}
