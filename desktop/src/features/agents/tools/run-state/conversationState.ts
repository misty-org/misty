import type {
  ConversationCollaboration,
  ConversationMode,
  PermissionMode,
} from "@misty/agent-kit/plans/planTypes";
import { changeDocument, readDocument } from "./documents";

export interface ConversationState {
  id: string;
  mode: ConversationMode;
  permissionMode: PermissionMode | "";
}

export const blankConversationState = (id: string): ConversationState => ({
  id,
  mode: "act",
  permissionMode: "",
});

export const readConversationState = (account: string, id: string) =>
  readDocument<ConversationState>(account, "collaboration", id, () => blankConversationState(id));

export const changeConversationState = <R>(
  account: string,
  id: string,
  change: (current: ConversationState) => { next?: ConversationState; result: R },
) =>
  changeDocument<ConversationState, R>(
    account,
    "collaboration",
    id,
    () => blankConversationState(id),
    change,
  );

export const conversationStateExists = async (account: string, id: string) =>
  readDocument<ConversationState | null>(account, "collaboration", id, () => null).then(Boolean);

export function collaborationOf(state: ConversationState): ConversationCollaboration {
  return { mode: state.mode, permissionMode: state.permissionMode };
}
