import { notify } from "@misty/ui";
import { readAPISessionGeneration } from "@/api/client/session";
import { useProfileWindowStore } from "@/features/app-windows";
import {
  agentAccountId,
  aiSurfaceAPI,
  computerKit,
  kitOf,
  missingKit,
  missingKitLine,
  runOnEngine,
  usePersonalAgentsStore,
  watchTurnItems,
} from "@/features/agents";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { botWorkspaceId, useBotsStore } from "@/features/sessions/bots_store";
import { createSpaceBotMention } from "@/features/sessions/bot_server_api";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { TeamRequest } from "./chat_agent_ports";
import { usePrivateRequests, type PrivateRequest } from "./private_requests_store";

export { usePrivateRequests, type PrivateRequest };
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
    entries: { ...entries, [entry.id]: { ...entries[entry.id], ...patch } },
  });
}
export function editRequest(entry: PrivateRequest, field: "prompt" | "result", text: string) {
  if (currentOwner(entry) && entry.status !== "running") update(entry, { [field]: text });
}
export function beginTeamHandoff(input: TeamRequest) {
  if (!hasTauriInternals() || !input.text.trim()) return;
  const entry: PrivateRequest = {
    ...input,
    id: crypto.randomUUID(),
    owner: ownerKey(),
    session: readAPISessionGeneration(),
    prompt: input.text,
    result: "",
    status: "draft",
  };
  if (!currentOwner(entry)) {
    notify({ message: "Open this Space in its own window to use Workbench.", tone: "error" });
    return;
  }
  showPrivateRequest(entry);
}

export function openBotHandoff(entry: PrivateRequest): boolean {
  if (!hasTauriInternals() || !currentOwner(entry) || entry.agent.kind !== "bot") return false;
  const bot = useBotsStore.getState().botsById[entry.agent.agent_id];
  if (!bot || bot.archived) {
    update(entry, { error: "This Bot is no longer available in Work." });
    return false;
  }
  const sourceMessageId = entry.threadId;
  if (entry.spaceId && entry.spaceId !== "direct" && sourceMessageId) {
    void createSpaceBotMention({
      spaceId: entry.spaceId,
      messageId: sourceMessageId,
      botId: bot.botId,
      conversationId: entry.conversationId || undefined,
    }).catch(() => undefined);
  }
  requestOpenRoute(`/work?workspace=${encodeURIComponent(botWorkspaceId(bot.botId))}`, false);
  return true;
}

// A tool can propose text for the private review screen. This path has no
// access to sendMessage and cannot populate the chat composer by itself.
export function reviewToolDraft(input: TeamRequest, body: string) {
  const entry: PrivateRequest = {
    ...input,
    text: "",
    id: crypto.randomUUID(),
    owner: ownerKey(),
    session: readAPISessionGeneration(),
    prompt: input.agent.agent_name + " prepared a draft for " + input.channelName + ".",
    result: body,
    status: "review",
  };
  if (!currentOwner(entry)) throw Error("Reopen the original Space to review drafts.");
  showPrivateRequest(entry);
}
function showPrivateRequest(entry: PrivateRequest) {
  const input = entry;
  const valid = Object.values(usePrivateRequests.getState().entries).filter(
    (r) => r.session === entry.session,
  );
  const existing = valid.find(
    (r) =>
      currentOwner(r) &&
      r.conversationId === input.conversationId &&
      r.threadId === input.threadId &&
      r.text === input.text &&
      (input.text !== "" || r.result === input.result) &&
      r.agent.agent_id === input.agent.agent_id,
  );
  if (!existing) {
    const retained = valid.filter(
      (r) => r.status === "running" || valid.indexOf(r) >= valid.length - 31,
    );
    usePrivateRequests.setState({
      entries: Object.fromEntries([...retained, entry].map((r) => [r.id, r])),
    });
  }
  const targetId = existing?.id ?? entry.id;
  requestOpenRoute(
    `/work?handoff=${encodeURIComponent(targetId)}&space=${encodeURIComponent(input.spaceId)}`,
    false,
  );
}
function active(entry: PrivateRequest) {
  const spaces = useSpacesStore.getState();
  const isDirect = entry.spaceId === "direct";
  if (
    !currentOwner(entry) ||
    spaces.referenceOnly ||
    (!isDirect && !spaces.spaces.some((s) => s.id === entry.spaceId))
  )
    throw new Error("Reopen the original chat to continue.");
  const { agents, accountId } = usePersonalAgentsStore.getState();
  const agent = agents.find(
    (a) =>
      a.id === entry.agent.agent_id &&
      (a.enabled || a.system_managed) &&
      (!a.owner_user_id || a.owner_user_id === entry.sender),
  );
  if (accountId !== entry.sender || !agent)
    throw new Error("This agent is no longer available in Work.");
  return agent;
}
const reason = (error: unknown) => (error instanceof Error ? error.message : String(error));
export async function runPrivateRequest(id: string) {
  const entry = usePrivateRequests.getState().entries[id];
  if (
    !hasTauriInternals() ||
    !entry ||
    !currentOwner(entry) ||
    entry.status !== "draft" ||
    !entry.prompt.trim()
  )
    return;
  update(entry, { status: "running", error: undefined, runId: undefined });
  try {
    active(entry);
    const here = await computerKit();
    const agent = active(entry);
    const missing = missingKit(kitOf(agent), agent.engine ?? "", here);
    if (missing.length) throw new Error(missingKitLine(missing, here));
    watchTurnItems();
    // No channel, messages, reply, attachment, or thread context is sent to the engine.
    const result = await runOnEngine({
      agent: { id: agent.id, engine: agent.engine ?? "" },
      spaceId: entry.spaceId === "direct" ? "" : entry.spaceId,
      key: `draft-${id}-${crypto.randomUUID()}`,
      prompt: entry.prompt.trim(),
      onStarted: (runId) => update(entry, { runId }),
    });
    if (result.error || !result.text.trim())
      throw new Error(result.error || "The agent returned no text.");
    update(entry, { status: "review", result: result.text.trim(), runId: undefined });
  } catch (error) {
    update(entry, { status: "draft", error: reason(error), runId: undefined });
  }
}
export async function stopPrivateRequest(entry: PrivateRequest) {
  if (!currentOwner(entry) || !entry.runId || entry.status !== "running") return;
  try {
    await aiSurfaceAPI.cancelInvocation(entry.runId);
  } catch (error) {
    update(entry, { error: reason(error) });
  }
}
