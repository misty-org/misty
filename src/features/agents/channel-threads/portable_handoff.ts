// Portable, review-first counterpart to T3 Code ContextHandoffDelivery.ts
// (3230a8a3, MIT © 2026 T3 Tools Inc.). Only materialized local history
// is in scope. No linked machine, provider resume token or channel write.
import { readAPISessionGeneration } from "@/api/client/session";
import { isMobileApp } from "@/shared/platform/mobile";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { invoke } from "@/native/invoke";
import {
  listPrivateDraftChannels,
  verifyLocalAgentTarget,
} from "@/features/agents/conversations/ask/local_agent_draft";
import { listEngines, listEngineModels } from "@/features/agents/engines/engines_api";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { selectedOtherDevice, supportsFileReview } from "./attachment_access";
import { useChannelDevicesStore } from "./channel_hosting";
import { handoffHistory, handoffPreview, type HistoryScope } from "./handoff_history";
import {
  capturePrivateDraft,
  runPrivateTurn,
  type FileReviewDraft,
  type FileReviewState,
} from "./private_file_run";
import { threadPromptLengthError } from "./thread_body";
import { useThreadStore } from "./thread_store";

function currentThread({ place, accountId }: FileReviewDraft) {
  const store = useThreadStore.getState();
  const entry = store.threads[place.threadId];
  const channel = store.channels[place.channelId];
  const confirmed = channel?.referenceSession;
  const row = channel?.threads.find((item) => item.id === place.threadId);
  if (
    !confirmed ||
    confirmed.accountId !== accountId ||
    confirmed.generation !== readAPISessionGeneration() ||
    channel.error ||
    !row ||
    row.conversation_id !== place.channelId ||
    row.space_id !== place.spaceId ||
    row.lease_user_id ||
    row.importing ||
    row.maker_user_id !== accountId ||
    !Array.isArray(row.members) ||
    row.members.some((id) => id !== accountId) ||
    !entry?.loaded ||
    entry.error ||
    entry.pending.length ||
    Object.keys(entry.live).length ||
    entry.place.threadId !== place.threadId ||
    [entry.place, channel.place].some(
      (saved) =>
        saved.spaceId !== place.spaceId ||
        saved.channelId !== place.channelId ||
        saved.agentId !== place.agentId ||
        saved.projectId !== place.projectId,
    )
  )
    throw Error("Open a loaded, idle private thread on this device first.");
  return entry;
}

export function handoffDraft(input: Omit<FileReviewDraft, "files">, engine: string) {
  if (!hasTauriInternals() || isMobileApp() || !supportsFileReview(engine))
    throw Error("Open this private chat in the desktop app.");
  if (!input.draft.trim() || input.reply || input.draft.trimStart().startsWith("/"))
    throw Error("Write a new plain text prompt without a command or reply.");
  const size = threadPromptLengthError(input.draft);
  if (size) throw Error(size);
  const draft = capturePrivateDraft({ ...input, files: [] });
  draft.verify();
  const { messages: opened, hasOlder } = currentThread(draft.input);
  const messages = handoffHistory(opened, input.accountId, input.place.threadId);
  if (!messages.length) throw Error("No previous conversation is available to include.");
  const verify = () => {
    draft.verify();
    const current = currentThread(draft.input);
    if (current.messages !== opened || current.hasOlder !== hasOlder)
      throw Error("The source history changed. Review it again.");
  };
  return { ...draft, verify, engine, messages, hasOlder, opened };
}
export type HandoffDraft = ReturnType<typeof handoffDraft>;

export async function verifyHandoffSource(review: HandoffDraft) {
  review.verify();
  const { place } = review.input;
  const { ctx, channel, agent: source } = await verifyLocalAgentTarget(place);
  review.verify();
  if (source.engine !== review.engine || (channel.project_id || "") !== place.projectId)
    throw Error("The source chat changed. Reopen the handoff.");
  return ctx;
}
export async function handoffTargets(review: HandoffDraft) {
  const { accountId, place, planning } = review.input;
  const ctx = await verifyHandoffSource(review);
  review.verify();
  const [channels, engines, installed] = await Promise.all([
    listPrivateDraftChannels(place.spaceId),
    listEngines(),
    invoke<{ engine: string; enabled: boolean }[]>("engine_channels_list"),
  ]);
  review.verify();
  const available = engines.filter(
    (cli) =>
      supportsFileReview(cli.id) &&
      cli.installed &&
      cli.supportsPrivateScratch === true &&
      cli.modes?.some((mode) => mode.kind === (planning ? "plans" : "asks")) &&
      installed.some((item) => item.engine === cli.id && item.enabled),
  );
  const groups = await Promise.all(
    available.map(async (cli) => {
      const local = channels.filter(
        (candidate) =>
          candidate.engine === cli.id &&
          candidate.spaceId === place.spaceId &&
          candidate.projectId === place.projectId &&
          !selectedOtherDevice(useChannelDevicesStore.getState(), candidate.channelId),
      );
      if (!local.length) return [];
      const models = await listEngineModels(cli.id);
      review.verify();
      ctx.guard();
      return local.flatMap((target) => {
        const roster = usePersonalAgentsStore.getState();
        const agent = roster.agents.find(
          (item) =>
            item.id === target.agentId &&
            item.space_id === place.spaceId &&
            item.enabled &&
            item.engine === cli.id &&
            item.owner_user_id === accountId,
        );
        if (!agent || roster.accountId !== accountId) return [];
        const verifyOwner = () => {
          review.verifyOwner();
          ctx.guard();
          const live = usePersonalAgentsStore.getState();
          if (
            live.accountId !== accountId ||
            !live.agents.includes(agent) ||
            !agent.enabled ||
            agent.owner_user_id !== accountId ||
            agent.engine !== cli.id ||
            selectedOtherDevice(useChannelDevicesStore.getState(), target.channelId)
          )
            throw Error("Return to the reviewed local agent and device.");
        };
        return models.flatMap((model) => {
          if (
            !model.id ||
            model.id === "default" ||
            !/^[a-z0-9][a-z0-9._:/@+[\]~-]{0,199}$/i.test(model.id)
          )
            return [];
          return [
            {
              id: JSON.stringify([target.channelId, agent.id, cli.id, model.id]),
              name: [agent.name, cli.name || cli.id, model.label || model.id].join(", "),
              engine: cli.id,
              model: model.id,
              agent,
              verifyOwner,
              instructions: [agent.name, agent.role, agent.instructions?.trim()]
                .filter(Boolean)
                .join("\n"),
              contextWindow:
                model.contextWindow && model.contextWindow > 0 ? model.contextWindow : undefined,
            },
          ];
        });
      });
    }),
  );
  review.verify();
  return groups
    .flat()
    .sort((a, b) => Number(a.engine === review.engine) - Number(b.engine === review.engine));
}
export type HandoffTarget = Awaited<ReturnType<typeof handoffTargets>>[number];

export function startHandoff(
  review: HandoffDraft,
  target: HandoffTarget,
  scope: HistoryScope,
  cap: number,
  prompt: string,
  update: (next: FileReviewState) => void,
) {
  return runPrivateTurn(target.verifyOwner, update, async (verify) => {
    verify();
    const current = (await handoffTargets(review)).find((item) => item.id === target.id);
    verify();
    if (
      !current ||
      current.instructions !== target.instructions ||
      current.name !== target.name ||
      current.contextWindow !== target.contextWindow ||
      handoffPreview(review, current, scope, cap).prompt !== prompt
    )
      throw Error("The agent, model or history changed. Review the handoff again.");
    const { planning, accountId } = review.input;
    return {
      agentId: current.agent.id,
      agentDefinition: current.agent,
      engineId: current.engine,
      modelId: current.model,
      prompt,
      executionMode: "user",
      mode: "drawer",
      surfaceId: "global",
      trigger: "message",
      context: [],
      permissionMode: planning ? "plan" : "supervised",
      collaborationMode: planning ? "plan" : "act",
      privateScratchRun: {
        accountId,
        verify: () => {
          verify();
          current.verifyOwner();
          review.verify();
        },
      },
      idempotencyKey: "portable-handoff:" + crypto.randomUUID(),
    };
  });
}
