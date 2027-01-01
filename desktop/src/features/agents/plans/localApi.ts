import {
  changeConversationState,
  collaborationOf,
  conversationStateExists,
  readConversationState,
} from "@features/agents/tools/run-state/conversationState";
import { agentAccountId } from "@features/agents/personal/agentAccount";
import { RunStateError } from "@features/agents/tools/run-state/documents";
import type { ConversationMode, PermissionMode } from "@misty/agent-kit/plans/planTypes";

function account(): string {
  const current = agentAccountId();
  if (!current) throw new RunStateError("not_found");
  return current;
}

export const localCollaborationAPI = {
  async get(conversationId: string) {
    const owner = account();
    if (!(await conversationStateExists(owner, conversationId)))
      throw new RunStateError("not_found");
    return collaborationOf(await readConversationState(owner, conversationId));
  },
  async setMode(conversationId: string, mode: ConversationMode) {
    if (!["act", "plan"].includes(mode)) throw new RunStateError("invalid");
    await changeConversationState(account(), conversationId, (state) => ({
      next: { ...state, mode },
      result: undefined,
    }));
    return { mode };
  },
  async setPermissionMode(conversationId: string, permissionMode: PermissionMode | "") {
    if (typeof permissionMode !== "string" || !/^[A-Za-z0-9_-]{0,64}$/.test(permissionMode))
      throw new RunStateError("invalid");
    await changeConversationState(account(), conversationId, (state) => ({
      next: { ...state, permissionMode },
      result: undefined,
    }));
    return { permissionMode };
  },
};
