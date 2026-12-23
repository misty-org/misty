import type { EngineAnswers } from "@misty/work/turns/question_answers";
import { invoke } from "@/native/invoke";

export const answerEngineQuestion = (
  runId: string,
  requestId: string,
  answers: EngineAnswers | null,
) => invoke<void>("engine_answer_question", { runId, requestId, answers });

export type PlanDecision = "approve" | "request_changes" | "defer";

interface PlanDecided {
  review: { status: string };
  native: boolean;
  continueInAuto: boolean;
}

export const respondToPlan = (planId: string, decision: PlanDecision, feedback?: string) =>
  invoke<PlanDecided>("engine_plan_respond", { planId, revision: null, decision, feedback });
