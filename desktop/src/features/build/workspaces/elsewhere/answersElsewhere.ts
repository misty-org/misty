import type { TurnAnswers } from "@features/agents/transcript";
import { skippedAnswer } from "@misty/agent-kit/turns/questionAnswers";
import { answerElsewhere, placeOfRun } from "./runElsewhere";

/** Answers the questions and plans of agents on another computer. */
export const questionsElsewhere = (
  engine: string,
): Required<Pick<TurnAnswers, "answerQuestion" | "decidePlan">> => ({
  answerQuestion: (runId, requestId, answers) =>
    answerElsewhere(
      runId,
      requestId,
      answers ? { kind: "input", answer: answers } : skippedAnswer(engine),
    ),
  async decidePlan({ turnId, review }, decision, feedback) {
    // The agent keeps waiting there, so nothing has to be told.
    if (decision === "defer")
      return { review: { status: "deferred" }, native: true, continueInAuto: false };
    // A plan without a request ended its turn, and the next message carries it out or changes it.
    const waits = review.state === "waiting" && Boolean(placeOfRun(turnId));
    if (waits) {
      const answer =
        decision === "approve"
          ? { plan: "approve" }
          : { plan: "keep_planning", ...(feedback ? { note: feedback } : {}) };
      await answerElsewhere(turnId, review.requestId, { kind: "plan", answer });
    }
    const status = decision === "approve" ? "approved" : "changes_requested";
    return { review: { status }, native: waits, continueInAuto: !waits && decision === "approve" };
  },
});
