import { create } from "zustand";
import type { NewThreadLink } from "./prompt_links";

// Incoming links are ephemeral. Keep them out of tab history, storage and
// cross-window broadcasts. Only the person reviewing the text may explicitly
// save an independent, encrypted device copy or choose a private destination.
export interface PromptReview {
  id: number;
  link: NewThreadLink;
  account: string;
  generation: number;
  profile: string;
  spaceId: string;
}
export const usePromptReview = create<{ pending?: PromptReview }>(() => ({}));

export function closePromptReview(review: PromptReview) {
  if (usePromptReview.getState().pending === review)
    usePromptReview.setState({ pending: undefined });
}
