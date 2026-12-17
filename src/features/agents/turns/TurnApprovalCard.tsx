import { useState } from "react";
import {
  approvalChoices,
  ApprovalActions,
  ApprovalWarnings,
  Input,
  QuestionPanel,
  Text,
} from "@misty/ui";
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
      {item.reason ? (
        <Text wrap size="meta" tone="muted">
          {item.reason}
        </Text>
      ) : null}
      {allowed &&
      !answers.notesInComposer &&
      choices.actions.some((option) => option.decision === "deny") ? (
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
