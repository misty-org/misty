import { invoke } from "@api/native/invoke";
import { hasTauriInternals } from "@shared/platform/tauri";

export type ChatRoleKind = "thread" | "worker" | "bot";

export interface ChatRoleRecord {
  conversationId: string;
  role: ChatRoleKind;
  parentConversationId?: string;
  botId?: string;
  previousRole?: ChatRoleKind;
  previousParentConversationId?: string;
  previousBotId?: string;
  undoToken?: string;
  updatedAtMs: number;
}

const LOCAL_ROLE_STORAGE_KEY = "misty.chat-roles.v1";

function readFallbackRoles(): Record<string, ChatRoleRecord> {
  try {
    const raw = window.localStorage.getItem(LOCAL_ROLE_STORAGE_KEY);
    if (!raw) return {};
    return JSON.parse(raw) as Record<string, ChatRoleRecord>;
  } catch {
    return {};
  }
}

function writeFallbackRoles(map: Record<string, ChatRoleRecord>): void {
  try {
    window.localStorage.setItem(LOCAL_ROLE_STORAGE_KEY, JSON.stringify(map));
  } catch {
    // Ignore storage quota errors in non-Tauri preview environments.
  }
}

export async function getChatRole(
  account: string,
  conversationId: string,
): Promise<ChatRoleRecord> {
  if (hasTauriInternals()) {
    return invoke<ChatRoleRecord>("agent_chat_role_get", {
      account: account || "local",
      conversationId,
    });
  }
  const existing = readFallbackRoles()[conversationId];
  return (
    existing ?? {
      conversationId,
      role: "thread",
      updatedAtMs: 0,
    }
  );
}

export async function changeChatRole(params: {
  account: string;
  conversationId: string;
  targetRole: ChatRoleKind;
  parentConversationId?: string;
  botId?: string;
  label?: string;
}): Promise<ChatRoleRecord> {
  if (hasTauriInternals()) {
    return invoke<ChatRoleRecord>("agent_chat_role_change", {
      account: params.account || "local",
      conversationId: params.conversationId,
      targetRole: params.targetRole,
      parentConversationId: params.parentConversationId ?? null,
      botId: params.botId ?? null,
      label: params.label ?? null,
    });
  }
  const map = readFallbackRoles();
  const prev = map[params.conversationId];
  const next: ChatRoleRecord = {
    conversationId: params.conversationId,
    role: params.targetRole,
    parentConversationId: params.targetRole === "worker" ? params.parentConversationId : undefined,
    botId: params.targetRole === "bot" ? params.botId : undefined,
    previousRole: prev?.role ?? "thread",
    previousParentConversationId: prev?.parentConversationId,
    previousBotId: prev?.botId,
    undoToken: `role_${Date.now().toString(36)}`,
    updatedAtMs: Date.now(),
  };
  map[params.conversationId] = next;
  writeFallbackRoles(map);
  return next;
}

export async function undoChatRoleChange(params: {
  account: string;
  conversationId: string;
  undoToken: string;
  label?: string;
}): Promise<ChatRoleRecord> {
  if (hasTauriInternals()) {
    return invoke<ChatRoleRecord>("agent_chat_role_undo", {
      account: params.account || "local",
      conversationId: params.conversationId,
      undoToken: params.undoToken,
      label: params.label ?? null,
    });
  }
  const map = readFallbackRoles();
  const prev = map[params.conversationId];
  if (!prev || prev.undoToken !== params.undoToken) {
    throw new Error("That role change was already superseded or undone.");
  }
  const restored: ChatRoleRecord = {
    conversationId: params.conversationId,
    role: prev.previousRole ?? "thread",
    parentConversationId: prev.previousParentConversationId,
    botId: prev.previousBotId,
    updatedAtMs: Date.now(),
  };
  map[params.conversationId] = restored;
  writeFallbackRoles(map);
  return restored;
}
