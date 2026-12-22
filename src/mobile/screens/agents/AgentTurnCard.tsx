import { useEffect, useState } from "react";
import { Button, Disclosure, Input, QuestionPanel, Spinner, Text } from "@misty/ui";
import { errorText } from "@/shared/lib/format";
import {
  answerMobileTurn,
  type MobileApprovalDecision,
  type MobileTurnItem,
} from "./mobile_agent_threads";

const FORCE_STOP_WAIT_MS = 10_000;

const APPROVAL_KIND_LABEL: Record<string, string> = {
  command: "Run a command",
  "file-read": "Read files",
  "file-change": "Change files",
  "mcp-elicitation": "Answer a connector",
  permission: "Change its permissions",
};

const STEP_TYPES = new Set<MobileTurnItem["type"]>([
  "command",
  "tool",
  "file_change",
  "file_read",
  "search",
  "subagent",
]);

function stepLabel(item: MobileTurnItem): string {
  if (item.title?.trim()) return item.title.trim();
  if (item.type === "command") return item.command || "Command";
  if (item.type === "tool") return item.name || "Tool";
  if (item.type === "file_change") return `Edited ${item.path || "file"}`;
  if (item.type === "file_read") return `Read ${item.path || "file"}`;
  if (item.type === "search") return item.queries[0] ? `Search: ${item.queries[0]}` : "Search";
  if (item.type === "subagent") return item.prompt || "Subagent";
  return item.type;
}

function ApprovalCard({
  threadId,
  item,
  allowed,
  onAnswer,
}: {
  threadId: string;
  item: Extract<MobileTurnItem, { type: "approval_request" }>;
  allowed: boolean;
  onAnswer?: (requestId: string, decision: MobileApprovalDecision) => Promise<void>;
}) {
  const [note, setNote] = useState("");
  const [sending, setSending] = useState(false);
  const [error, setError] = useState("");

  const answer = async (decision: MobileApprovalDecision) => {
    setSending(true);
    setError("");
    try {
      if (onAnswer) {
        await onAnswer(item.requestId, decision);
      } else {
        await answerMobileTurn(threadId, item.requestId, decision);
      }
    } catch (reason) {
      setError(errorText(reason));
      setSending(false);
    }
  };

  return (
    <QuestionPanel
      label="Approval"
      title={
        <Text wrap size="control" tone="bright" weight="medium">
          {item.prompt}
        </Text>
      }
      aside={APPROVAL_KIND_LABEL[item.kind] ?? item.kind}
      error={error}
      actions={
        allowed ? (
          <>
            <Button
              variant="primary"
              disabled={sending}
              onClick={() => void answer({ decision: "allow_once" })}
            >
              Allow once
            </Button>
            <Button disabled={sending} onClick={() => void answer({ decision: "allow_thread" })}>
              Allow for this thread
            </Button>
            <Button disabled={sending} onClick={() => void answer({ decision: "allow_always" })}>
              Always
            </Button>
            <Button
              variant="quiet"
              disabled={sending}
              onClick={() => {
                const said = note.trim();
                void answer(
                  said ? { decision: "deny_with_note", note: said } : { decision: "deny" },
                );
              }}
            >
              Deny
            </Button>
          </>
        ) : undefined
      }
    >
      {item.reason ? (
        <Text wrap size="meta" tone="muted">
          {item.reason}
        </Text>
      ) : null}
      {allowed ? (
        <Input
          aria-label="Why not"
          placeholder="Say why, then deny"
          value={note}
          disabled={sending}
          onChange={(event) => setNote(event.target.value)}
        />
      ) : null}
    </QuestionPanel>
  );
}

function PlanReviewCard({
  threadId,
  item,
  allowed,
  onAnswer,
}: {
  threadId: string;
  item: Extract<MobileTurnItem, { type: "proposed_plan" }>;
  allowed: boolean;
  onAnswer?: (requestId: string, decision: MobileApprovalDecision) => Promise<void>;
}) {
  const [note, setNote] = useState("");
  const [sending, setSending] = useState(false);
  const [error, setError] = useState("");
  const waitingRequestId = item.review.state === "waiting" ? item.review.requestId : "";

  const answer = async (decision: MobileApprovalDecision) => {
    if (!waitingRequestId) return;
    setSending(true);
    setError("");
    try {
      if (onAnswer) {
        await onAnswer(waitingRequestId, decision);
      } else {
        await answerMobileTurn(threadId, waitingRequestId, decision);
      }
    } catch (reason) {
      setError(errorText(reason));
      setSending(false);
    }
  };

  return (
    <QuestionPanel
      label="Proposed plan"
      title={
        <Text wrap size="control" tone="bright" weight="medium">
          Proposed plan
        </Text>
      }
      aside={item.review.state === "approved" ? "Approved" : undefined}
      error={error}
      actions={
        allowed && waitingRequestId ? (
          <>
            <Button
              variant="primary"
              disabled={sending}
              onClick={() => void answer({ decision: "allow_once" })}
            >
              Approve plan
            </Button>
            <Button
              variant="quiet"
              disabled={sending}
              onClick={() => {
                const said = note.trim();
                void answer(
                  said ? { decision: "deny_with_note", note: said } : { decision: "deny" },
                );
              }}
            >
              Keep planning
            </Button>
          </>
        ) : undefined
      }
    >
      <Text wrap size="body" className="whitespace-pre-wrap">
        {item.markdown}
      </Text>
      {allowed && waitingRequestId ? (
        <Input
          aria-label="Feedback on plan"
          placeholder="Ask for changes"
          value={note}
          disabled={sending}
          onChange={(event) => setNote(event.target.value)}
        />
      ) : null}
    </QuestionPanel>
  );
}

export function AgentTurnContent({
  threadId,
  items,
  fallbackText,
  live,
  canAnswer,
  stoppedBy,
  stopRequested,
  stopRequestedAt,
  onForceStop,
  onAnswer,
}: {
  threadId: string;
  items: MobileTurnItem[];
  fallbackText?: string;
  live: boolean;
  canAnswer: boolean;
  stoppedBy?: string | null;
  stopRequested?: boolean;
  stopRequestedAt?: number;
  onForceStop?: () => void;
  onAnswer?: (requestId: string, decision: MobileApprovalDecision) => Promise<void>;
}) {
  const [forceStopReady, setForceStopReady] = useState(false);

  const hasUnresponsiveItem = items.some(
    (item) => item.type === "interrupt_request" && Boolean(item.unresponsiveAtMs),
  );

  useEffect(() => {
    if (!live || !stopRequested || hasUnresponsiveItem) return;
    const elapsed = stopRequestedAt ? Date.now() - stopRequestedAt : 0;
    const remaining = Math.max(0, FORCE_STOP_WAIT_MS - elapsed);
    const timer = setTimeout(() => setForceStopReady(true), remaining);
    return () => clearTimeout(timer);
  }, [live, stopRequested, stopRequestedAt, hasUnresponsiveItem]);

  const steps = items.filter((item) => STEP_TYPES.has(item.type));
  const reasoning = items
    .filter(
      (item): item is Extract<MobileTurnItem, { type: "reasoning" }> => item.type === "reasoning",
    )
    .map((item) => item.text)
    .join("\n")
    .trim();
  const assistantTexts = items
    .filter(
      (item): item is Extract<MobileTurnItem, { type: "assistant_message" }> =>
        item.type === "assistant_message" && !item.parentId && Boolean(item.text.trim()),
    )
    .map((item) => item.text);
  const approvals = live
    ? items.filter(
        (item): item is Extract<MobileTurnItem, { type: "approval_request" }> =>
          item.type === "approval_request" &&
          !item.answer &&
          item.status !== "completed" &&
          item.status !== "cancelled" &&
          item.status !== "failed",
      )
    : [];
  const plans = items.filter(
    (item): item is Extract<MobileTurnItem, { type: "proposed_plan" }> =>
      item.type === "proposed_plan" && Boolean(item.markdown.trim()),
  );
  const errors = items.filter(
    (item): item is Extract<MobileTurnItem, { type: "error" }> => item.type === "error",
  );

  const displayText = assistantTexts.join("\n\n") || fallbackText?.trim() || "";
  const showForceStop =
    live && stopRequested && (hasUnresponsiveItem || forceStopReady) && onForceStop;

  return (
    <div className="flex flex-col gap-2">
      {reasoning ? (
        <Disclosure kind="row" title="Thinking">
          <Text wrap size="meta" tone="muted" className="whitespace-pre-wrap">
            {reasoning}
          </Text>
        </Disclosure>
      ) : null}

      {steps.length > 0 ? (
        <Disclosure kind="row" title={steps.length === 1 ? "1 step" : `${steps.length} steps`}>
          <div className="flex flex-col gap-1">
            {steps.map((step) => (
              <Text key={step.id} size="meta" tone="muted" wrap>
                {stepLabel(step)}
              </Text>
            ))}
          </div>
        </Disclosure>
      ) : null}

      {displayText ? (
        <Text wrap size="body" className="whitespace-pre-wrap">
          {displayText}
        </Text>
      ) : null}

      {plans.map((plan) => (
        <PlanReviewCard
          key={plan.id}
          threadId={threadId}
          item={plan}
          allowed={canAnswer && live}
          onAnswer={onAnswer}
        />
      ))}

      {approvals.map((approval) => (
        <ApprovalCard
          key={approval.id}
          threadId={threadId}
          item={approval}
          allowed={canAnswer}
          onAnswer={onAnswer}
        />
      ))}

      {errors.map((err) => (
        <Text key={err.id} size="meta" tone="danger" wrap>
          {err.failure.message}
        </Text>
      ))}

      {showForceStop ? (
        <QuestionPanel
          label="Force stop"
          title={
            <Text wrap size="control" tone="bright" weight="medium">
              The engine hasn&apos;t stopped
            </Text>
          }
          actions={
            <Button variant="primary" onClick={onForceStop}>
              Force stop
            </Button>
          }
        >
          <Text wrap size="meta" tone="muted">
            It didn&apos;t answer the request to stop. Force stop ends its process.
          </Text>
        </QuestionPanel>
      ) : null}

      {live ? (
        <div className="flex items-center gap-2 pt-1">
          <Spinner />
          <Text size="meta" tone="muted">
            {stopRequested ? "Stopping" : approvals.length > 0 ? "Waiting for you" : "Working"}
          </Text>
        </div>
      ) : null}

      {!live && stoppedBy ? (
        <Text size="meta" tone="muted">
          Stopped
        </Text>
      ) : null}
    </div>
  );
}
