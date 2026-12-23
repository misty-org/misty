import { useState } from "react";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { setPermissionMode } from "@/features/agents/plans/permission_mode";
import { useCollaborationStore } from "@/features/agents/plans/store";
import type { ItemOf } from "@misty/work/turns/turn_item_types";
import {
  buildCollapsedProposedPlanPreviewMarkdown,
  buildProposedPlanMarkdownFilename,
} from "@misty/work/plans/proposed_plan";
import { exportPlan } from "@/features/agents/plans/export_plan";
import {
  planApprovedPrompt,
  planStatus,
  planTitle,
  settledPlan,
} from "@misty/work/plans/plan_review";
import { Button, ProposedPlan, Text, Textarea } from "@misty/ui";
import { useTurnAnswers, type PlanDecision } from "@/features/agents/turns/turn_answers";
import { respondToPlan } from "./engine_api";

export function EnginePlanReview(props: {
  item: ItemOf<"proposed_plan">;
  ended?: boolean;
  conversationId?: string;
  onSend?: (prompt: string) => void;
}) {
  const { item } = props;
  const { decidePlan } = useTurnAnswers();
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
      const changes = decision === "request_changes" ? feedback.trim() : undefined;
      const outcome = await (decidePlan
        ? decidePlan(item, decision, changes)
        : respondToPlan(item.planId, decision, changes));
      setDecided(outcome.review.status);
      if (decision === "approve") {
        await setPermissionMode(props.conversationId, "accept-edits");
        await useCollaborationStore.getState().setMode(props.conversationId, "act");
        if (outcome.continueInAuto) props.onSend?.(planApprovedPrompt);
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
    <ProposedPlan
      key={item.planId}
      title={planTitle(item.markdown)}
      markdown={item.markdown}
      status={draft ? "Writing" : !open ? (settledPlan[status] ?? status) : undefined}
      onDownload={() => exportPlan(item.markdown)}
      filename={buildProposedPlanMarkdownFilename(item.markdown)}
      onSave={
        props.conversationId && !draft
          ? async (name) => {
              const { savePlanToWorkspace } = await import("@/features/agents/plans/save_plan");
              await savePlanToWorkspace(props.conversationId!, name, item.markdown);
            }
          : undefined
      }
      renderMarkdown={(markdown) => <MistyMarkdown>{markdown}</MistyMarkdown>}
      buildPreview={buildCollapsedProposedPlanPreviewMarkdown}
      onQuote={
        open && !busy
          ? (quote) => {
              setChanging(true);
              setFeedback(
                (previous) =>
                  [previous.trimEnd(), quote.replace(/^/gm, "> ")].filter(Boolean).join("\n\n") +
                  "\n\n",
              );
            }
          : undefined
      }
    >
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
    </ProposedPlan>
  );
}
