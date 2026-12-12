import { useState } from "react";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { setPermissionMode } from "@/features/agents/plans/permission_mode";
import { useCollaborationStore } from "@/features/agents/plans/store";
import type { ItemOf, PlanReviewState } from "@/features/agents/turns/turn_item_types";
import { Button, Surface, Text, Textarea } from "@misty/ui";
import { respondToPlan, type PlanDecision } from "./engine_api";

const PLAN_APPROVED_PROMPT = "The plan is approved. Go ahead and carry it out.";

const settledLabel: Record<string, string> = {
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
  return (
    markdown
      .split("\n")
      .map((line) => line.replace(/^#+/, "").trim())
      .find(Boolean)
      ?.slice(0, 80) ?? ""
  );
}

export function planStatus(item: ItemOf<"proposed_plan">, ended: boolean) {
  const status = reviewStatus[item.review.state];
  if (ended && status === "draft") return "expired";
  return status;
}

export function EnginePlanReview(props: {
  item: ItemOf<"proposed_plan">;
  ended?: boolean;
  conversationId?: string;
  onSend?: (prompt: string) => void;
}) {
  const { item } = props;
  const draft = (item.streaming || item.review.state === "draft") && !props.ended;
  const known = planStatus(item, Boolean(props.ended));
  const [decided, setDecided] = useState<string>();
  const status = decided && known === "awaiting_review" ? decided : known;
  const [changing, setChanging] = useState(false);
  const [feedback, setFeedback] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const open = !draft && (status === "awaiting_review" || status === "deferred");

  const decide = async (decision: PlanDecision) => {
    setBusy(true);
    setError("");
    try {
      const outcome = await respondToPlan(
        item.planId,
        decision,
        decision === "request_changes" ? feedback.trim() : undefined,
      );
      setDecided(outcome.review.status);
      if (decision === "approve") {
        await setPermissionMode(props.conversationId, "accept-edits");
        await useCollaborationStore.getState().setMode(props.conversationId, "act");
        if (outcome.continueInAuto) props.onSend?.(PLAN_APPROVED_PROMPT);
      } else if (decision === "request_changes" && !outcome.native && feedback.trim()) {
        props.onSend?.(feedback.trim());
      }
      setChanging(false);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Surface
      as="section"
      tone="faint"
      radius="xl"
      className="grid gap-3 px-4 py-3.5"
      aria-label="Plan"
    >
      <header className="flex items-center justify-between gap-2">
        <Text size="control" weight="medium" tone="default">
          {planTitle(item.markdown) || "Plan"}
        </Text>
        {draft ? (
          <Text bare size="caption" tone="muted" className="shrink-0">
            Writing
          </Text>
        ) : null}
        {!draft && !open ? (
          <Text bare size="caption" tone="muted" className="shrink-0">
            {settledLabel[status] ?? status}
          </Text>
        ) : null}
      </header>
      <div className="max-h-105 overflow-auto">
        <MistyMarkdown>{item.markdown}</MistyMarkdown>
      </div>
      {open ? (
        changing ? (
          <div className="grid gap-2">
            <Textarea
              aria-label="What to change"
              placeholder="What should change"
              value={feedback}
              onChange={(event) => setFeedback(event.target.value)}
            />
            <div className="flex flex-wrap gap-2">
              <Button
                variant="primary"
                disabled={busy || !feedback.trim()}
                onClick={() => void decide("request_changes")}
              >
                Send changes
              </Button>
              <Button variant="quiet" disabled={busy} onClick={() => setChanging(false)}>
                Cancel
              </Button>
            </div>
          </div>
        ) : (
          <div className="flex flex-wrap gap-2">
            <Button variant="primary" disabled={busy} onClick={() => void decide("approve")}>
              Approve
            </Button>
            <Button disabled={busy} onClick={() => setChanging(true)}>
              Request changes
            </Button>
            <Button variant="quiet" disabled={busy} onClick={() => void decide("defer")}>
              Not now
            </Button>
          </div>
        )
      ) : null}
      {error ? (
        <Text wrap size="meta" tone="danger" className="m-0" role="alert">
          {error}
        </Text>
      ) : null}
    </Surface>
  );
}
