import { createContext } from "react";

export const TurnReviewOwner = createContext<
  | {
      account: string;
      spaceId: string;
      personal: boolean;
      conversationId: string;
    }
  | undefined
>(undefined);

export const ReviewDraftContext = createContext<((comment: string) => void) | undefined>(undefined);

/** Appends a formatted review note onto an existing unsent composer draft without sending it. */
export function appendFormattedDraft(before: string, addition: string): string {
  const trimmed = addition.trim();
  if (!trimmed) return before;
  return before.trim() ? `${before}\n\n${trimmed}` : trimmed;
}
