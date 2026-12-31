export type ConversationMode = "act" | "plan";

export type PermissionMode = string;

export interface ConversationCollaboration {
  mode: ConversationMode;
  permissionMode: PermissionMode | "";
}
