import { localCollaborationAPI } from "./localApi";
import type {
  ConversationCollaboration,
  ConversationMode,
  PermissionMode,
} from "@misty/work/plans/planTypes";

export const collaborationAPI = {
  get: (conversationId: string): Promise<ConversationCollaboration> =>
    localCollaborationAPI.get(conversationId),
  setMode: (conversationId: string, mode: ConversationMode) =>
    localCollaborationAPI.setMode(conversationId, mode),
  setPermissionMode: (conversationId: string, permissionMode: PermissionMode | "") =>
    localCollaborationAPI.setPermissionMode(conversationId, permissionMode),
};
