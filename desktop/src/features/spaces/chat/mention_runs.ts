import { create } from "zustand";
import { notify } from "@misty/ui";
import { createBotJobsApi } from "@misty/work/bots/bot_jobs_api";
import { createSpaceBotMention, updateOwnerBotMention } from "@misty/work/bots/bots_api";
import { makeBotId } from "@misty/work/bots/bot_records";
import { hostRemoteTurnStart } from "@misty/work/host/host_requests";
import { apiRequest } from "@/api/client/request";
import { readAPISessionGeneration } from "@/api/client/session";
import { useProfileWindowStore } from "@/features/app-windows";
import { agentAccountId } from "@/features/agents";
import { botWorkspaceId, useBotsStore, type StoredBotRecord } from "@/features/sessions";
import { errorText } from "@/shared/lib/format";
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
  mentionId?: string;
  jobId?: string;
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

function buildMentionPrompt(entry: PrivateRequest): string {
  const lines = [
    `Space mention in ${entry.channelName} (Space ${entry.spaceId}).`,
    entry.threadId ? `Thread message ID: ${entry.threadId}` : null,
    "Prepare a concise private draft reply for the owner to review and post as themselves.",
    "Never post directly to the Space.",
    "",
    entry.prompt.trim() || entry.text.trim(),
  ].filter((line): line is string => line !== null);
  return lines.join("\n");
}

/**
 * Records a Space `@mention`, launches a headless Bot job with the thread context,
 * and stores the draft reply for owner-only approval and posting. Surfaces real errors.
 */
export async function triggerSpaceMentionHandover(
  entry: PrivateRequest,
  bot: StoredBotRecord,
): Promise<void> {
  const targetDeviceId = bot.default_device_id || bot.deviceId || "";
  const sourceMessageId = entry.threadId || entry.conversationId || entry.id;

  let mentionId: string | undefined;
  let mentionRevision = 0;

  if (entry.spaceId) {
    try {
      const created = await createSpaceBotMention(apiRequest, {
        spaceId: entry.spaceId,
        messageId: sourceMessageId,
        botId: bot.botId,
        conversationId: entry.conversationId || undefined,
      });
      mentionId = created.mention.id;
      mentionRevision = created.mention.revision;
      update(entry, { mentionId, error: undefined });
    } catch (err) {
      const msg = errorText(err);
      update(entry, { error: msg });
      notify({ tone: "error", message: msg });
      return;
    }
  }

  const prompt = buildMentionPrompt(entry);
  const runId = makeBotId("mrun");
  const requestId = makeBotId("mreq");

  try {
    const job = await createBotJobsApi(apiRequest).createJob(bot.botId, {
      id: runId,
      session_id: bot.sessionId,
      device_id: targetDeviceId,
      card_version: bot.card_version || 1,
      title: `Space mention in ${entry.channelName}`.slice(0, 120),
      origin_kind: "mention",
    });
    update(entry, { jobId: job.id });
  } catch (err) {
    const msg = errorText(err);
    update(entry, { error: msg });
    notify({ tone: "error", message: msg });
    return;
  }

  if (!targetDeviceId) {
    return;
  }

  try {
    const ack = await hostRemoteTurnStart(targetDeviceId, {
      session: bot.sessionId,
      run_id: runId,
      request_id: requestId,
      client_message_id: requestId,
      provider: bot.provider,
      model: bot.model || undefined,
      location: bot.locationOverride || undefined,
      instructions: bot.instructions || undefined,
      prompt,
    });
    if (!ack.accepted) {
      const msg = ack.message || "Bot host could not start the Space mention job.";
      update(entry, { error: msg });
      notify({ tone: "error", message: msg });
      return;
    }
    const draftBody = ack.raw?.trim() || "";
    if (draftBody && mentionId) {
      await updateOwnerBotMention(apiRequest, {
        botId: bot.botId,
        mentionId,
        draftBody,
        expectedRevision: mentionRevision,
      });
      update(entry, { result: draftBody, status: "review" });
    }
  } catch (err) {
    const msg = errorText(err);
    update(entry, { error: msg });
    notify({ tone: "error", message: msg });
  }
}

export function openRequestedBot(entry: PrivateRequest): boolean {
  if (!hasTauriInternals() || !currentOwner(entry)) return false;
  const bot = useBotsStore.getState().botsById[entry.agent.agent_id];
  if (!bot || bot.archived) {
    update(entry, { error: "This Bot is no longer available in Work." });
    return false;
  }
  void triggerSpaceMentionHandover(entry, bot);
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
