import { useState } from "react";
import { Button, Input, QuestionPanel, Text } from "@misty/ui";
import type { ApprovalDecision, ItemOf, RequestKind } from "./turn_item_types";
import { useTurnAnswers } from "./turn_answers";
import { reloadAlwaysGrants } from "./always_grants";

const kindLabel: Record<RequestKind, string> = {
  command: "Run a command",
  "file-read": "Read files",
  "file-change": "Change files",
  "mcp-elicitation": "Answer a connector",
  permission: "Change its permissions",
};

export function TurnApprovalCard(props: { runId: string; item: ItemOf<"approval_request"> }) {
  const { item } = props;
  const answers = useTurnAnswers();
  const [note, setNote] = useState("");
  const [sending, setSending] = useState(false);
  const [error, setError] = useState("");
  const allowed = answers.mayAnswer(props.runId);

  const answer = async (decision: ApprovalDecision) => {
    setSending(true);
    setError("");
    try {
      await answers.answer(props.runId, item.requestId, decision);
      if (decision.decision === "allow_always") reloadAlwaysGrants();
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
    <QuestionPanel
      label="Approval"
      title={
        <Text wrap size="control" tone="bright" weight="medium">
          {item.prompt}
        </Text>
      }
      aside={kindLabel[item.kind]}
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
            <Button variant="quiet" disabled={sending} onClick={deny}>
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
      {allowed && !answers.notesInComposer ? (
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
