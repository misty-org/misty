import type { BotJobRecord } from "@misty/work/bots/bot_job_types";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import {
  draftPrPrompt,
  pushBranchPrompt,
  type BotCodeReviewData,
} from "@misty/work/bots/bot_code_review";
import { hasTauriInternals } from "@/shared/platform/tauri";

export { extractBotCodeReview, type BotCodeReviewData } from "@misty/work/bots/bot_code_review";

export async function dispatchBotBranchPush(options: {
  branch: string;
  folder: string;
  isLocalTarget: boolean;
  deliverPrompt: (prompt: string) => Promise<boolean>;
}): Promise<void> {
  if (options.folder && options.isLocalTarget && hasTauriInternals()) {
    await repositoryForgeAPI.push(options.folder);
    return;
  }
  const ok = await options.deliverPrompt(pushBranchPrompt(options.branch));
  if (!ok) throw new Error(`Could not dispatch push for branch "${options.branch}".`);
}

export async function dispatchBotDraftPr(options: {
  branch: string;
  job: BotJobRecord;
  review: BotCodeReviewData;
  folder: string;
  isLocalTarget: boolean;
  deliverPrompt: (prompt: string) => Promise<boolean>;
}): Promise<void> {
  const title = options.review.prTitle?.trim() || options.job.title || `Draft: ${options.branch}`;
  const body = options.review.prBody?.trim() || options.job.report?.done || "";
  if (options.folder && options.isLocalTarget && hasTauriInternals()) {
    await repositoryForgeAPI.createPullRequest(
      options.folder,
      title,
      body,
      options.review.baseBranch || undefined,
      true,
    );
    return;
  }
  const ok = await options.deliverPrompt(draftPrPrompt(options.branch, title));
  if (!ok) throw new Error(`Could not dispatch draft PR for branch "${options.branch}".`);
}
