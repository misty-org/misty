import { useState } from "react";
import {
  approvalChoices,
  ApprovalActions,
  ApprovalCard,
  ApprovalWarnings,
  Input,
} from "@misty-ui/desktop";
import type { ApprovalDecision, ItemOf } from "@misty/agent-kit/turns/turnItemTypes";
import { requestWords } from "@misty/agent-kit/turns/turnBody";
import { useTurnAnswers } from "./turnAnswers";

export function TurnApprovalCard(props: { runId: string; item: ItemOf<"approval_request"> }) {
  return <ApprovalRequest key={JSON.stringify([props.runId, props.item.requestId])} {...props} />;
}

function ApprovalRequest(props: { runId: string; item: ItemOf<"approval_request"> }) {
  const { item } = props;
  const choices = approvalChoices(item.options);
  const answers = useTurnAnswers();
  const [note, setNote] = useState("");
  const [sending, setSending] = useState(false);
  const [error, setError] = useState("");
  const allowed = answers.mayAnswer(props.runId);

  const answer = async (decision: ApprovalDecision) => {
    if (sending || !answers.mayAnswer(props.runId)) return;
    setSending(true);
    setError("");
    try {
      await answers.answer(props.runId, item.requestId, decision);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
      setSending(false);
    }
  };
  const deny = () => {
    const said = note.trim();
    void answer(said ? { decision: "deny_with_note", note: said } : { decision: "deny" });
  };

  return (
    <ApprovalCard
      kind={item.kind}
      title={requestWords[item.kind]}
      prompt={item.prompt}
      reason={item.reason}
      error={error}
      actions={
        allowed ? (
          <ApprovalActions
            choices={choices}
            disabled={sending}
            onChoose={(decision) => {
              if (decision === "deny") deny();
              else void answer({ decision });
            }}
          />
        ) : undefined
      }
    >
      <ApprovalWarnings choices={choices} />
      {allowed &&
      !answers.notesInComposer &&
      choices.actions.some((option) => option.decision === "deny") ? (
        <Input
          wide
          aria-label="Why not"
          placeholder="Say why, then deny"
          value={note}
          disabled={sending}
          onChange={(event) => setNote(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && note.trim()) {
              event.preventDefault();
              deny();
            }
          }}
        />
      ) : null}
    </ApprovalCard>
  );
}
