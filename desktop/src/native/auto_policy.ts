import { invoke } from "@/shared/platform/native_invoke";

export type ClaudeReviewer = "misty_judge" | "claude_classifier";

export interface AutoJudgeConfig {
  enabled: boolean;
  claudeReviewer: ClaudeReviewer;
  judgeProvider: string;
  judgeModel: string;
  timeoutMs: number;
}

export interface AutoPolicyDocument {
  environment: string;
  alwaysAllow: string[];
  askFirst: string[];
  neverAllow: string[];
  notes: string;
}

export interface RepoAutoPolicy {
  folder: string;
  path: string;
  exists: boolean;
  document: AutoPolicyDocument;
  markdown: string;
  ignoredAlwaysAllowCount: number;
}

export interface BuiltinGuardrail {
  id: string;
  title: string;
  description: string;
}

export interface JudgeOption {
  id: string;
  label: string;
  installed: boolean;
}

export interface AutoPolicySnapshot {
  config: AutoJudgeConfig;
  personal: AutoPolicyDocument;
  personalMarkdown: string;
  repo: RepoAutoPolicy | null;
  linkedFolders: string[];
  builtinGuardrails: BuiltinGuardrail[];
  availableJudges: JudgeOption[];
}

export type LoggedDecision = "allow" | "ask" | "deny";
export type DecisionSource = "guardrail" | "rule" | "judge" | "user";

export interface ApprovalDecisionEntry {
  id: string;
  createdAt: number;
  conversationId: string;
  runId: string;
  folder: string;
  engine: string;
  tool: string;
  summary: string;
  decision: LoggedDecision;
  source: DecisionSource;
  reason: string;
  ruleMatched?: string | null;
  autoApproved: boolean;
  hardcodedGuardrail: boolean;
}

export function autoPolicyGet(params: {
  account?: string | null;
  repoFolder?: string | null;
}): Promise<AutoPolicySnapshot> {
  return invoke<AutoPolicySnapshot>("auto_policy_get", {
    account: params.account ?? null,
    repoFolder: params.repoFolder ?? null,
  });
}

export function autoPolicySaveConfig(params: {
  account?: string | null;
  config: AutoJudgeConfig;
}): Promise<AutoJudgeConfig> {
  return invoke<AutoJudgeConfig>("auto_policy_save_config", {
    account: params.account ?? null,
    config: params.config,
  });
}

export function autoPolicySavePersonal(params: {
  account?: string | null;
  policy: AutoPolicyDocument;
}): Promise<AutoPolicyDocument> {
  return invoke<AutoPolicyDocument>("auto_policy_save_personal", {
    account: params.account ?? null,
    policy: params.policy,
  });
}

export function autoPolicySaveRepo(params: {
  account?: string | null;
  repoFolder: string;
  policy: AutoPolicyDocument;
}): Promise<RepoAutoPolicy> {
  return invoke<RepoAutoPolicy>("auto_policy_save_repo", {
    account: params.account ?? null,
    repoFolder: params.repoFolder,
    policy: params.policy,
  });
}

export function autoPolicyAppendAllowRule(params: {
  account?: string | null;
  rule: string;
}): Promise<AutoPolicyDocument> {
  return invoke<AutoPolicyDocument>("auto_policy_append_allow_rule", {
    account: params.account ?? null,
    rule: params.rule,
  });
}

export function approvalDecisionsList(params: {
  account?: string | null;
  decision?: LoggedDecision | "all" | null;
  query?: string | null;
  limit?: number | null;
}): Promise<ApprovalDecisionEntry[]> {
  return invoke<ApprovalDecisionEntry[]>("approval_decisions_list", {
    account: params.account ?? null,
    decision: params.decision ?? null,
    query: params.query ?? null,
    limit: params.limit ?? null,
  });
}

export function approvalDecisionsClear(params: { account?: string | null }): Promise<void> {
  return invoke<void>("approval_decisions_clear", {
    account: params.account ?? null,
  });
}
