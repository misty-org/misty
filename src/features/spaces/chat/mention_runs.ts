import { create } from "zustand";
import { notify } from "@misty/ui";
import { readAPISessionGeneration } from "@/api/client/session";
import { spaceWindow, useProfileWindowStore } from "@/features/app-windows";
import {
  agentAccountId,
  aiSurfaceAPI,
  computerKit,
  kitOf,
  missingKit,
  missingKitLine,
  runOnEngine,
  spaceAgentsAPI,
  usePersonalAgentsStore,
  watchTurnItems,
} from "@/features/agents";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { TeamRequest } from "./chat_agent_ports";

// Kept in this window only. The route contains a random lookup key, never a
// message, result or agent name. Loading or replaying a chat cannot create work.
export interface PrivateRequest extends TeamRequest {
  id: string;
  session: number;
  owner: string;
  prompt: string;
  result: string;
  status: "draft" | "running" | "review";
  runId?: string;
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
    entry.sender === agentAccountId() &&
    entry.spaceId === spaceWindow().spaceId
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
  requestOpenRoute(
    `/spaces/${encodeURIComponent(input.spaceId)}/workbench?handoff=${existing?.id ?? entry.id}`,
    true,
  );
}
function active(entry: PrivateRequest) {
  const spaces = useSpacesStore.getState();
  if (
    !currentOwner(entry) ||
    spaces.referenceOnly ||
    !spaces.spaces.some((s) => s.id === entry.spaceId)
  )
    throw new Error("Reopen the original Space to continue.");
  const { agents, accountId } = usePersonalAgentsStore.getState();
  const agent = agents.find(
    (a) =>
      a.id === entry.agent.agent_id &&
      a.enabled &&
      !a.system_managed &&
      a.space_id === entry.spaceId,
  );
  if (accountId !== entry.sender || !agent)
    throw new Error("This agent is no longer available in this Space.");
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
    const [directory, here] = await Promise.all([
      spaceAgentsAPI.list(entry.spaceId),
      computerKit(),
    ]);
    const agent = active(entry);
    const linked = directory.agents.find((a) => a.agent_id === agent.id);
    if (!linked?.project_member) throw new Error("Join this agent’s project to run it.");
    const missing = missingKit(kitOf(agent), agent.engine ?? "", here);
    if (missing.length) throw new Error(missingKitLine(missing, here));
    watchTurnItems();
    // No channel, messages, reply, attachment, or thread context is sent to the engine.
    const result = await runOnEngine({
      agent: { id: agent.id, engine: agent.engine ?? "" },
      spaceId: entry.spaceId,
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
