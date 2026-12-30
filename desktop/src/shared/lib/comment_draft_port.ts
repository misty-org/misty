import { createPort } from "./seams";

export type CommentDraftTargetKind = "thread" | "new-thread" | "bot";

export interface CommentDraftTarget {
  id: string;
  name: string;
  kind: CommentDraftTargetKind;
  detail?: string;
  folderPath?: string;
  branch?: string;
}

export interface CommentDraftOutcome {
  targetId?: string;
  targetName?: string;
  route?: string;
}

/**
 * Inserts a formatted artifact or page comment thread into a Build thread, a new Build thread,
 * or a Bot chat composer draft without auto-sending.
 */
export const commentDraftPort = createPort<{
  targets(spaceId?: string): CommentDraftTarget[];
  insertDraft(
    targetId: string,
    text: string,
    options?: { navigate?: boolean },
  ): Promise<CommentDraftOutcome> | CommentDraftOutcome;
}>("Comment drafts");
