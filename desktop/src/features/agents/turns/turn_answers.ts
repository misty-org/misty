import { createContext, useContext } from "react";
import { invoke } from "@/native/invoke";
import type { EngineAnswers } from "@misty/work/turns/question_answers";
import type { ApprovalDecision, ItemOf } from "@misty/work/turns/turn_item_types";

export interface TurnAnswers {
  mayAnswer(runId: string): boolean;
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
