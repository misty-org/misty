import { useLayoutEffect } from "react";
import {
  isAPISessionTransitioning,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { currentProfile, setBrowserWebviewsSuspended, spaceWindow } from "@/features/app-windows";
import { WorkDraftDialog } from "@/features/spaces";
import { closePromptReview, usePromptReview, type PromptReview } from "@/shared/lib/prompt_review";

function current(review: PromptReview) {
  return (
    usePromptReview.getState().pending === review &&
    !isAPISessionTransitioning() &&
    review.account === readAPIAccountId() &&
    review.generation === readAPISessionGeneration() &&
    review.profile === currentProfile().id &&
    review.spaceId === spaceWindow().spaceId
  );
}

export function PromptLinkHost({ account, spaceId }: { account?: string; spaceId?: string }) {
  const review = usePromptReview((s) => s.pending);
  const visible =
    review && account === review.account && spaceId === review.spaceId && current(review);
  useLayoutEffect(() => {
    if (review && !visible) closePromptReview(review);
  }, [review, visible]);
  if (!review || !visible) return null;
  return <Review key={review.id} review={review} />;
}

// The link only suggests text. The person picks the workspace and sends it.
function Review({ review }: { review: PromptReview }) {
  const { link } = review;
  const reference =
    link.kind === "pull-request" ? link.pullRequest.url : (link.repository?.url ?? undefined);
  const hidden = link.prompt?.hiddenCharacters ?? 0;
  useLayoutEffect(() => {
    setBrowserWebviewsSuspended(true, "incoming-prompt");
    return () => setBrowserWebviewsSuspended(false, "incoming-prompt");
  }, []);
  return (
    <WorkDraftDialog
      title="Review linked prompt"
      spaceId={review.spaceId}
      prompt={[link.prompt?.text, reference].filter(Boolean).join("\n\n")}
      notice={
        "A link outside Misty wrote this text. Read it before you use it." +
        (hidden ? ` Removed ${hidden} hidden ${hidden === 1 ? "character" : "characters"}.` : "")
      }
      checkOwner={() => {
        if (!current(review)) throw Error("Reopen the link in the original Space.");
      }}
      onClose={() => closePromptReview(review)}
    />
  );
}
