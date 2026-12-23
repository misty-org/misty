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
