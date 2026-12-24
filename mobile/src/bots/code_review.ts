import type { BotCodeReviewData } from "@misty/work/bots/bot_code_review";
import type { GitDiffFile } from "@misty/work/git/repository_types";
import { splitPatch } from "@misty/work/project/git_patch";

/** The files a job changed. A patch without git's own headers is one piece. */
export function reviewFiles({ patch }: BotCodeReviewData): GitDiffFile[] {
  if (!patch.trim()) return [];
  const files = splitPatch(patch);
  if (files.length) return files;
  const lines = patch.split("\n");
  const count = (sign: string) => lines.filter((line) => line.startsWith(sign) && !line.startsWith(sign.repeat(3))).length;
  const path = /^\+\+\+ (?:b\/)?([^\t\n]+)/m.exec(patch)?.[1] ?? "Changes";
  return [{ path, previousPath: null, added: count("+"), removed: count("-"), patch }];
}
