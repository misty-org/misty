import type { BotJobRecord, BotRecordedFact } from "./bot_job_types";

export interface BotCodeReviewData {
  branch: string;
  patch: string;
  baseBranch?: string;
  repositoryFolder?: string;
  prTitle?: string;
  prBody?: string;
  prUrl?: string;
}

const CODE_REVIEW_ACTION_KINDS = new Set([
  "code_review",
  "push_branch",
  "open_draft_pr",
  "pull_request",
  "draft_pr",
]);

const BRANCH_COMMAND_PATTERN =
  /\bgit\s+(?:checkout\s+-b|switch\s+-c|branch\s+(?:--create\s+)?|push(?:\s+-u|\s+--set-upstream)?\s+\S+)\s+([A-Za-z0-9._/-]+)/i;
const BRANCH_LABEL_PATTERN = /\bbranch\s*[:=]\s*["'`]?([A-Za-z0-9._/-]+)["'`]?/i;

function looksLikeUnifiedPatch(text: string): boolean {
  if (!text) return false;
  if (/^diff --git /m.test(text)) return true;
  return /^--- /m.test(text) && /^\+\+\+ /m.test(text) && /^@@ /m.test(text);
}

function parseJsonObject(raw: string): Record<string, unknown> | null {
  const trimmed = raw.trim();
  if (!trimmed.startsWith("{") || !trimmed.endsWith("}")) return null;
  try {
    const parsed: unknown = JSON.parse(trimmed);
    return parsed && typeof parsed === "object" && !Array.isArray(parsed)
      ? (parsed as Record<string, unknown>)
      : null;
  } catch {
    return null;
  }
}

function readString(obj: Record<string, unknown>, ...keys: string[]): string {
  for (const key of keys) {
    const value = obj[key];
    if (typeof value === "string" && value.trim()) return value.trim();
  }
  return "";
}

function extractBranchFromText(text: string): string {
  const fromCmd = BRANCH_COMMAND_PATTERN.exec(text)?.[1];
  if (fromCmd) return fromCmd.replace(/^refs\/heads\//, "");
  const fromLabel = BRANCH_LABEL_PATTERN.exec(text)?.[1];
  if (fromLabel) return fromLabel.replace(/^refs\/heads\//, "");
  return "";
}

function factHasCodeReviewSignal(fact: BotRecordedFact): boolean {
  if (fact.kind === "git_diff" || fact.kind === "code_review") return true;
  if (fact.details && looksLikeUnifiedPatch(fact.details)) return true;
  if (/\b(?:git\s+diff|draft\s+pr|pull\s+request|code\s+review)\b/i.test(fact.summary)) return true;
  return false;
}

/**
 * Extracts branch, unified diff patch, and draft-PR metadata from a Bot job report
 * and its recorded proof facts so `<BotCodeReviewCard />` renders whenever a job
 * produced code changes or draft-PR review items.
 */
export function extractBotCodeReview(job: BotJobRecord): BotCodeReviewData | null {
  const report = job.report;
  const facts = report?.proof?.length ? report.proof : job.recorded_facts;

  let branch = report?.code_review?.branch?.trim() ?? "";
  let patch = report?.code_review?.patch ?? "";
  let baseBranch = report?.code_review?.base_branch?.trim() || undefined;
  let repositoryFolder = report?.code_review?.repository_folder?.trim() || undefined;
  let prTitle = report?.code_review?.pr_title?.trim() || undefined;
  let prBody = report?.code_review?.pr_body?.trim() || undefined;
  let prUrl = report?.code_review?.pr_url?.trim() || undefined;
  let hasExplicitSignal = Boolean(report?.code_review && (branch || patch.trim()));

  for (const fact of facts) {
    if (factHasCodeReviewSignal(fact)) {
      hasExplicitSignal = true;
    }
    const details = fact.details ?? "";
    if (details) {
      const obj = parseJsonObject(details);
      if (obj) {
        const jsonBranch = readString(obj, "branch", "head_branch", "feature_branch");
        const jsonPatch = readString(obj, "patch", "diff", "unified_diff");
        if (!branch && jsonBranch) branch = jsonBranch;
        if (!patch && jsonPatch) patch = jsonPatch;
        if (!baseBranch) baseBranch = readString(obj, "base_branch", "base") || undefined;
        if (!repositoryFolder) {
          repositoryFolder =
            readString(obj, "repository_folder", "repo_folder", "folder") || undefined;
        }
        if (!prTitle) prTitle = readString(obj, "pr_title", "title") || undefined;
        if (!prBody) prBody = readString(obj, "pr_body", "body") || undefined;
        if (!prUrl) prUrl = readString(obj, "pr_url", "url") || undefined;
        if (jsonBranch || jsonPatch) hasExplicitSignal = true;
      } else if (!patch && looksLikeUnifiedPatch(details)) {
        patch = details;
        hasExplicitSignal = true;
      }
    }
    if (!branch) {
      branch = extractBranchFromText(`${fact.summary}\n${details}`);
    }
    if (!prUrl && fact.url && /\/(?:pull|merge_requests)\//i.test(fact.url)) {
      prUrl = fact.url;
      hasExplicitSignal = true;
    }
  }

  for (const item of report?.needs_you ?? []) {
    if (CODE_REVIEW_ACTION_KINDS.has(item.action_kind)) {
      hasExplicitSignal = true;
      if (!branch && item.target_id?.trim()) {
        branch = item.target_id.trim().replace(/^refs\/heads\//, "");
      }
      if (!branch) {
        branch = extractBranchFromText(item.label);
      }
      if (!prUrl && item.url) prUrl = item.url;
    }
  }

  if (!hasExplicitSignal && !patch.trim()) return null;
  if (!branch && !patch.trim()) return null;

  return {
    branch,
    patch,
    ...(baseBranch ? { baseBranch } : {}),
    ...(repositoryFolder ? { repositoryFolder } : {}),
    ...(prTitle ? { prTitle } : {}),
    ...(prBody ? { prBody } : {}),
    ...(prUrl ? { prUrl } : {}),
  };
}

const CANT_RUN_PATTERN = /\b(?:docker|xcode|xcodebuild|simulator|gui|display|x11|wayland)\b/i;

/** What Misty itself recorded during a job, from the report when there is one. */
export const recordedFactsOf = (job: BotJobRecord): BotRecordedFact[] =>
  job.report?.proof.length ? job.report.proof : job.recorded_facts;

const factFailed = (fact: BotRecordedFact) =>
  fact.passed === false || (typeof fact.exit_code === "number" && fact.exit_code !== 0);

/** How the last recorded test run of a job went. */
export function testResultOf(job: BotJobRecord): { label: string; tone?: "red" | "green" } {
  const fact = [...recordedFactsOf(job)].reverse().find((item) => item.kind === "test");
  if (!fact) return { label: "Tests not run" };
  if (!factFailed(fact)) return { label: "Tests passed", tone: "green" };
  return {
    label:
      typeof fact.exit_code === "number" ? `Tests failed (exit ${fact.exit_code})` : "Tests failed",
    tone: "red",
  };
}

/** What the command lock kept the job from running, or nothing. */
export function commandLockWarning(job: BotJobRecord): string | null {
  const hit = recordedFactsOf(job).find(
    (fact) =>
      (factFailed(fact) || fact.kind === "refused") &&
      CANT_RUN_PATTERN.test(`${fact.summary} ${fact.details ?? ""}`),
  );
  return hit ? `Can't run here inside command lock: ${hit.summary}` : null;
}

export const plainBranch = (branch: string) => branch.trim().replace(/^refs\/heads\//, "");

/** Bots never push to a repository's main branch. */
export const isProtectedBranch = (branch: string) =>
  ["", "main", "master"].includes(plainBranch(branch).toLowerCase());

/** What the Bot is asked when its owner wants the branch pushed from another computer. */
export const pushBranchPrompt = (branch: string) =>
  `Push feature branch "${branch}" to origin (never push directly to main or master).`;

export const draftPrPrompt = (branch: string, title: string) =>
  `Open a draft pull request for feature branch "${branch}" titled "${title}" (draft only; do not merge).`;
