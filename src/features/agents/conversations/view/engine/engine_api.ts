import { invoke } from "@/native/invoke";

export type EngineAnswers = Record<string, string | string[]>;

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

export interface AlwaysGrant {
  engine: string;
  kind: string;
  rule: string;
  createdMs: number;
}

export const listAlwaysGrants = (account: string, channel: string) =>
  invoke<AlwaysGrant[]>("engine_always_grants", { account, channel });

export const removeAlwaysGrant = (account: string, channel: string, grant: AlwaysGrant) =>
  invoke<boolean>("engine_always_grant_remove", {
    account,
    channel,
    engine: grant.engine,
    kind: grant.kind,
    rule: grant.rule,
  });
