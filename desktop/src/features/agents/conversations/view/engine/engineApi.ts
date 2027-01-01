import type { EngineAnswers } from "@misty/agent-kit/turns/questionAnswers";
import type { PlanDecided, PlanDecision } from "@features/agents/turns/turnAnswers";
import { invoke } from "@api/native/invoke";

export const answerEngineQuestion = (
  runId: string,
  requestId: string,
  answers: EngineAnswers | null,
) => invoke<void>("engine_answer_question", { runId, requestId, answers });

export const respondToPlan = (planId: string, decision: PlanDecision, feedback?: string) =>
  invoke<PlanDecided>("engine_plan_respond", { planId, revision: null, decision, feedback });
