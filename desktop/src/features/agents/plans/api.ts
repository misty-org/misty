import { localCollaborationAPI } from "./localApi";
import type {
  ConversationCollaboration,
  ConversationMode,
  PermissionMode,
} from "@misty/agent-kit/plans/planTypes";

export const collaborationAPI = {
  get: (conversationId: string): Promise<ConversationCollaboration> =>
    localCollaborationAPI.get(conversationId),
  setMode: (conversationId: string, mode: ConversationMode) =>
    localCollaborationAPI.setMode(conversationId, mode),
  setPermissionMode: (conversationId: string, permissionMode: PermissionMode | "") =>
    localCollaborationAPI.setPermissionMode(conversationId, permissionMode),
};
