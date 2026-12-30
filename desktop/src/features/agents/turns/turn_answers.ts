import { createContext, useContext } from "react";
import { invoke } from "@/native/invoke";
import type { EngineAnswers } from "@misty/work/turns/question_answers";
import type { ApprovalDecision, ItemOf } from "@misty/work/turns/turn_item_types";

export interface TurnAnswers {
  mayAnswer(runId: string): boolean;
  /** Per-question eligibility when plain questions may be answered by teammates while approvals stay with the sender. */
  mayAnswerQuestion?(runId: string, item: ItemOf<"input_request">): boolean;
  /** Whether the viewer may skip an open question. Defaults to true when `mayAnswerQuestion` allows answering. */
  maySkipQuestion?(runId: string, item: ItemOf<"input_request">): boolean;
  /** Optional quiet status/reason shown on an open question card (e.g. "Open to teammates" or "The sender's computer is offline."). */
  questionHint?(runId: string, item: ItemOf<"input_request">): string | undefined;
  /** Who answered a completed question, when known (e.g. "You" or a teammate's name). */
  questionAnsweredBy?(runId: string, item: ItemOf<"input_request">): string | undefined;
  answer(runId: string, requestId: string, decision: ApprovalDecision): Promise<void>;
  notesInComposer: boolean;
  /** For runs of another computer. Without these, the questions and plans of runs here are answered. */
  answerQuestion?(runId: string, requestId: string, answers: EngineAnswers | null): Promise<void>;
  decidePlan?(
    item: ItemOf<"proposed_plan">,
    decision: PlanDecision,
    feedback?: string,
  ): Promise<PlanDecided>;
}

export type PlanDecision = "approve" | "request_changes" | "defer";

export interface PlanDecided {
  review: { status: string };
  /** Whether the agent itself was waiting for the decision. */
  native: boolean;
  continueInAuto: boolean;
}

export const answerHere = (
  runId: string,
  requestId: string,
  decision: ApprovalDecision,
  byUser?: string,
) =>
  invoke<void>(
    "engine_answer_approval",
    byUser ? { runId, requestId, decision, byUser } : { runId, requestId, decision },
  );

const local: TurnAnswers = {
  mayAnswer: () => true,
  answer: (runId, requestId, decision) => answerHere(runId, requestId, decision),
  notesInComposer: false,
};

export const TurnAnswersContext = createContext<TurnAnswers>(local);

export const useTurnAnswers = () => useContext(TurnAnswersContext);
