import type { ItemOf, PlanReviewState } from "../turns/turn_item_types";
import { proposedPlanTitle } from "./proposed_plan_text";

/** What is sent when an approved plan has no turn left to carry it out. */
export const planApprovedPrompt = "The plan is approved. Go ahead and carry it out.";

/** How a plan that waits for nothing ended. */
export const settledPlan: Record<string, string> = {
  approved: "Approved",
  changes_requested: "Changes requested",
  deferred: "Not now",
  expired: "No longer current",
  superseded: "Replaced by a newer plan",
  cancelled: "Cancelled",
};

const reviewStatus: Record<PlanReviewState["state"], string> = {
  draft: "draft",
  waiting: "awaiting_review",
  approved: "approved",
  keep_planning: "changes_requested",
  superseded: "superseded",
};

export function planTitle(markdown: string) {
  const first = markdown
    .split("\n")
    .map((line) => line.replace(/^#+/, "").trim())
    .find(Boolean);
  return proposedPlanTitle(markdown) || first?.slice(0, 80) || "Plan";
}

export function planStatus(item: ItemOf<"proposed_plan">, ended: boolean) {
  const status = reviewStatus[item.review.state];
  return ended && status === "draft" ? "expired" : status;
}
