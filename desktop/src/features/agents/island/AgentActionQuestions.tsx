import { Fragment, useState, type ReactNode } from "react";
import type { BotApprovalQuestion } from "@misty/agent-kit/bots/botJobTypes";
import { Button } from "@misty-ui/desktop";
import { ErrorNotice } from "@features/agents/conversations/ErrorNotice";
import {
  actionQuestionHasDetails,
  actionQuestionRemembers,
  actionQuestionText,
  answerActionQuestion,
  closeActionQuestion,
  useFloatingQuestions,
} from "./actionQuestions";
import { OwnerQuestion } from "./OwnerQuestion";
import { liveAgentName } from "@shared/lib/liveAgentsPort";
import { StatusRow, StatusTable } from "@features/agents/progress/StatusTable";

/** Shows what a Bot asks. Its card and its sign-ins are the Bot's, so the app's Bots answer it. */
export type AskOfBot = (question: BotApprovalQuestion) => ReactNode;

export function AgentActionQuestions({ ofBot }: { ofBot: AskOfBot }) {
  const questions = useFloatingQuestions();
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  if (!questions.length) return null;
  const answer = (id: string, allow: boolean, remember = false) => {
    setBusy(id);
    setError("");
    void answerActionQuestion(id, allow, remember)
      .catch(() =>
        setError(
          remember
            ? "Misty couldn’t remember that approval, so nothing was done. Try again."
            : "That question already closed. Nothing was done.",
        ),
      )
      .finally(() => setBusy(""));
  };
  return (
    <div className="grid gap-1" role="group" aria-label="Agent needs your OK">
      {questions.map((question) => {
        const name = liveAgentName(question.agentId) || "Your agent";
        if (question.question?.bot_id)
          return <Fragment key={question.id}>{ofBot(question.question)}</Fragment>;
        if (question.question)
          return (
            <OwnerQuestion
              key={question.id}
              question={question.question}
              name={name}
              onAnswered={() => closeActionQuestion(question.id)}
            />
          );
        const closed = busy === question.id;
        return (
          <StatusTable
            key={question.id}
            label={`${name} needs your OK`}
            actions={
              <>
                <Button
                  variant="primary"
                  disabled={closed}
                  onClick={() => answer(question.id, true)}
                >
                  Accept and continue
                </Button>
                {question.rememberable && question.origin ? (
                  <Button disabled={closed} onClick={() => answer(question.id, true, true)}>
                    Accept and remember
                  </Button>
                ) : null}
                <Button disabled={closed} onClick={() => answer(question.id, false)}>
                  Deny
                </Button>
              </>
            }
          >
            <StatusRow
              state="waiting"
              verb="Waiting for you"
              sub={
                [
                  question.reason,
                  question.rememberable && question.origin
                    ? `${actionQuestionRemembers(question)}.`
                    : "",
                ]
                  .filter(Boolean)
                  .join(" ") || undefined
              }
            >
              {actionQuestionText(question, name)}
              {actionQuestionHasDetails(question) ? (
                <span
                  className="mt-1.5 block max-h-64 overflow-auto whitespace-pre-wrap [overflow-wrap:anywhere]"
                  tabIndex={0}
                >
                  {question.control}
                </span>
              ) : null}
            </StatusRow>
          </StatusTable>
        );
      })}
      <ErrorNotice message={error} onDismiss={() => setError("")} />
    </div>
  );
}
