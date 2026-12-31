import { useCallback, type Dispatch, type ReactNode, type SetStateAction } from "react";
import { notify } from "@misty-ui/desktop";
import { appendFormattedDraft, ReviewDraftContext } from "./turnReviewContext";

/**
 * Provides turn-diff review note drafting into the open thread's unsent composer draft.
 * Nothing is sent until the person submits it from the composer.
 */
export function ReviewDraftProvider({
  setDraft,
  disabled = false,
  onDraftAdded,
  children,
}: {
  setDraft: Dispatch<SetStateAction<string>>;
  disabled?: boolean;
  onDraftAdded?(): void;
  children: ReactNode;
}) {
  const handleDraft = useCallback(
    (comment: string) => {
      const trimmed = comment.trim();
      if (!trimmed) return;
      try {
        setDraft((before) => appendFormattedDraft(before, trimmed));
        onDraftAdded?.();
      } catch (cause) {
        notify({
          tone: "error",
          message:
            cause instanceof Error && cause.message
              ? cause.message
              : "Couldn’t add review note to composer draft.",
        });
      }
    },
    [setDraft, onDraftAdded],
  );
  return (
    <ReviewDraftContext.Provider value={disabled ? undefined : handleDraft}>
      {children}
    </ReviewDraftContext.Provider>
  );
}
