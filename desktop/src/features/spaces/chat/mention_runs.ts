import { create } from "zustand";
import { notify } from "@misty/ui";
import { readAPISessionGeneration } from "@/api/client/session";
import { useProfileWindowStore } from "@/features/app-windows";
import { agentAccountId } from "@/features/agents";
import { botWorkspaceId, useBotsStore } from "@/features/sessions/bots_store";
import { createSpaceBotMention } from "@misty/work/bots/bots_api";
import { apiRequest } from "@/api/client/request";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { TeamRequest } from "./chat_agent_ports";

// Kept in this window only. The route contains a random lookup key, never a
// message, result or Bot name. Loading or replaying a chat cannot create work.
export interface PrivateRequest extends TeamRequest {
  id: string;
  session: number;
  owner: string;
  prompt: string;
  result: string;
  status: "draft" | "review";
  error?: string;
}

export const usePrivateRequests = create<{ entries: Record<string, PrivateRequest> }>(() => ({
  entries: {},
}));

function ownerKey() {
  const { profile, windowId } = useProfileWindowStore.getState();
  return JSON.stringify([agentAccountId(), profile.id, windowId]);
}
export function currentOwner(entry: PrivateRequest) {
  return (
    entry.session === readAPISessionGeneration() &&
    entry.owner === ownerKey() &&
    entry.sender === agentAccountId()
  );
}
function update(entry: PrivateRequest, patch: Partial<PrivateRequest>) {
  const { entries } = usePrivateRequests.getState();
  if (!entries[entry.id] || entry.session !== readAPISessionGeneration()) return;
  usePrivateRequests.setState({
    entries: { ...entries, [entry.id]: { ...entries[entry.id]!, ...patch } },
  });
}
export function editRequest(entry: PrivateRequest, field: "prompt" | "result", text: string) {
  if (currentOwner(entry)) update(entry, { [field]: text });
}
function privateRequest(
  input: TeamRequest,
  request: Pick<PrivateRequest, "prompt" | "result" | "status">,
): PrivateRequest {
  return {
    ...input,
    ...request,
    id: crypto.randomUUID(),
    owner: ownerKey(),
    session: readAPISessionGeneration(),
  };
}
export function beginTeamRequest(input: TeamRequest) {
  if (!hasTauriInternals() || !input.text.trim()) return;
  const entry = privateRequest(input, { prompt: input.text, result: "", status: "draft" });
  if (!currentOwner(entry)) {
    notify({ message: "Open this Space in its own window to use Work.", tone: "error" });
    return;
  }
  showPrivateRequest(entry);
}

// A tool can propose text for the private review screen. This path has no
// access to sendMessage and cannot populate the chat composer by itself.
export function reviewToolDraft(input: TeamRequest, body: string) {
  const entry = privateRequest(
    { ...input, text: "" },
    {
      prompt: `${input.agent.agent_name} prepared a draft for ${input.channelName}.`,
      result: body,
      status: "review",
    },
  );
  if (!currentOwner(entry)) throw Error("Reopen the original Space to review drafts.");
  showPrivateRequest(entry);
}

export function openRequestedBot(entry: PrivateRequest): boolean {
  if (!hasTauriInternals() || !currentOwner(entry)) return false;
  const bot = useBotsStore.getState().botsById[entry.agent.agent_id];
  if (!bot || bot.archived) {
    update(entry, { error: "This Bot is no longer available in Work." });
    return false;
  }
  if (entry.spaceId && entry.threadId) {
    void createSpaceBotMention(apiRequest, {
      spaceId: entry.spaceId,
      messageId: entry.threadId,
      botId: bot.botId,
      conversationId: entry.conversationId || undefined,
    }).catch(() => undefined);
  }
  requestOpenRoute(`/work?workspace=${encodeURIComponent(botWorkspaceId(bot.botId))}`, false);
  return true;
}
function showPrivateRequest(entry: PrivateRequest) {
  const valid = Object.values(usePrivateRequests.getState().entries).filter(
    (r) => r.session === entry.session,
  );
  const existing = valid.find(
    (r) =>
      currentOwner(r) &&
      r.conversationId === entry.conversationId &&
      r.threadId === entry.threadId &&
      r.text === entry.text &&
      (entry.text !== "" || r.result === entry.result) &&
      r.agent.agent_id === entry.agent.agent_id,
  );
  if (!existing)
    usePrivateRequests.setState({
      entries: Object.fromEntries([...valid.slice(-31), entry].map((r) => [r.id, r])),
    });
  const targetId = existing?.id ?? entry.id;
  requestOpenRoute(
    `/work?request=${encodeURIComponent(targetId)}&space=${encodeURIComponent(entry.spaceId)}`,
    false,
  );
}
