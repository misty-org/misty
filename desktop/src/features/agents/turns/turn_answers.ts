import { createContext, useContext } from "react";
import { invoke } from "@/native/invoke";
import type { ApprovalDecision } from "@misty/work/turns/turn_item_types";

export interface TurnAnswers {
  mayAnswer(runId: string): boolean;
  answer(runId: string, requestId: string, decision: ApprovalDecision): Promise<void>;
  notesInComposer: boolean;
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
