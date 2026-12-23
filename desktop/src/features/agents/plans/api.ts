import { localCollaborationAPI } from "./local_api";
import type {
  AgentPlan,
  AgentPlanPayload,
  AgentQuestionAnswer,
  AgentQuestionSet,
  ConversationCollaboration,
  ConversationMode,
  PermissionMode,
} from "@misty/work/plans/plan_types";

export const collaborationAPI = {
  get: (conversationId: string): Promise<ConversationCollaboration> =>
    localCollaborationAPI.get(conversationId),
  setMode: (conversationId: string, mode: ConversationMode) =>
    localCollaborationAPI.setMode(conversationId, mode),
  setPermissionMode: (conversationId: string, permissionMode: PermissionMode | "") =>
    localCollaborationAPI.setPermissionMode(conversationId, permissionMode),
  answer: (
    questionSetId: string,
    answers: AgentQuestionAnswer[],
    conversationId: string,
  ): Promise<{ questionSet: AgentQuestionSet; continuation?: { prompt: string } }> =>
    localCollaborationAPI.answer(questionSetId, answers, conversationId),
  approvePlan: (plan: AgentPlan) => localCollaborationAPI.approvePlan(plan),
  revisePlan: (plan: AgentPlan, payload: AgentPlanPayload) =>
    localCollaborationAPI.revisePlan(plan, payload),
  rejectPlan: (plan: AgentPlan) => localCollaborationAPI.rejectPlan(plan),
};
