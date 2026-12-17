// Adapted from T3 Code modelPickerKeys.ts, ComposerFooterControls.tsx and
// chatViewSend.ts (3230a8a3, MIT © 2026 T3 Tools Inc.). The provider instance
// is an exact, private local channel and agent. A model name alone never routes.
import { invoke } from "@/native/invoke";
import type { AgentProfile } from "@/shared/schemas";
import { listPrivateDraftChannels } from "@/features/agents/conversations/ask/local_agent_draft";
import { privatePromptModels } from "@/features/agents/conversations/ask/linked_prompt_models";
import { effectiveEffort } from "@/features/agents/conversations/composer/controls/engine_options";
import { containsReviewCredential } from "@/features/agents/conversations/composer/review_credentials";
import {
  listEngines,
  listEngineModels,
  type EngineInfo,
} from "@/features/agents/engines/engines_api";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { selectedOtherDevice, supportsFileReview } from "./attachment_access";
import { useChannelDevicesStore } from "./channel_hosting";
import type { Comparison } from "./model_comparison";

const MODEL_KEY_PREFIX = "model:";
export function modelPickerModelKey(instanceId: string, slug: string): string {
  return `${MODEL_KEY_PREFIX}${instanceId.length}:${instanceId}${slug}`;
}

export function namedModel(id: string) {
  return id && id !== "default" && /^[a-z0-9][a-z0-9._:/@+[\]~-]{0,199}$/i.test(id);
}

export interface ProviderChoice {
  engine: string;
  channelId: string;
  agentId: string;
  key: string;
  id: string;
  name: string;
  effort: string;
  profile: readonly string[];
}

function profileOf(agent: AgentProfile) {
  return [agent.name, agent.role || "", agent.instructions.trim()];
}

function localAgent(review: Comparison, engine: string, channelId: string, agentId: string) {
  const { accountId, place } = review.input;
  const roster = usePersonalAgentsStore.getState();
  if (
    roster.accountId !== accountId ||
    selectedOtherDevice(useChannelDevicesStore.getState(), channelId)
  )
    return;
  return roster.agents.find(
    (agent) =>
      agent.id === agentId &&
      agent.enabled &&
      !agent.system_managed &&
      agent.engine === engine &&
      agent.owner_user_id === accountId &&
      agent.space_id === place.spaceId &&
      (agent.project_id || "") === place.projectId,
  );
}

export function reviewedAgent(review: Comparison, choice: ProviderChoice) {
  const agent = localAgent(review, choice.engine, choice.channelId, choice.agentId);
  if (!agent || JSON.stringify(profileOf(agent)) !== JSON.stringify(choice.profile))
    throw Error("The reviewed private agent or device changed.");
  return agent;
}

export function canReadComparisonFiles(review: Comparison, cli: EngineInfo | undefined) {
  const { files } = review.input;
  if (!files.length) return true;
  return (
    cli?.supportsPrivateComparisonFiles === true &&
    cli.supportsPrivateAttachments === true &&
    (!files.some((file) => file.mimeType.startsWith("image/")) || cli.supportsImages === true)
  );
}

export async function comparisonOptions(review: Comparison, only?: readonly ProviderChoice[]) {
  review.verify();
  const { place, planning, accountId } = review.input;
  const [channels, available, enabled] = await Promise.all([
    listPrivateDraftChannels(place.spaceId),
    listEngines(),
    invoke<{ engine: string; enabled: boolean }[]>("engine_channels_list"),
  ]);
  review.verify();
  const candidates = channels.filter(
    (channel) =>
      channel.spaceId === place.spaceId &&
      channel.projectId === place.projectId &&
      (channel.engine !== review.engine ||
        (channel.channelId === place.channelId && channel.agentId === place.agentId)) &&
      (!only ||
        only.some(
          (pick) =>
            pick.channelId === channel.channelId &&
            pick.agentId === channel.agentId &&
            pick.engine === channel.engine,
        )),
  );
  const choices = new Map<string, ProviderChoice>();
  for (const cli of available) {
    if (
      !supportsFileReview(cli.id) ||
      !cli.installed ||
      cli.supportsPrivateWorktrees !== true ||
      !canReadComparisonFiles(review, cli) ||
      !enabled.some((item) => item.engine === cli.id && item.enabled) ||
      !cli.modes?.some((mode) => mode.kind === (planning ? "plans" : "asks"))
    )
      continue;
    const matching = candidates.filter((channel) => cli.id === channel.engine);
    if (!matching.length) continue;
    const models = await listEngineModels(cli.id);
    review.verify();
    for (const candidate of matching) {
      const { channelId, agentId } = candidate;
      if (!localAgent(review, cli.id, channelId, agentId)) continue;
      // Require a fresh server device decision and a native catalog hit.
      // Private comparisons cannot route to a paired device or custom alias.
      const listed = await privatePromptModels(candidate, accountId, review.verify);
      review.verify();
      const agent = localAgent(review, cli.id, channelId, agentId);
      if (!agent) continue;
      const profile = profileOf(agent);
      if (containsReviewCredential([agent.name, agent.role, agent.instructions].join("\n")))
        continue;
      const instanceId = JSON.stringify([cli.id, channelId, agentId]);
      for (const model of models) {
        if (!namedModel(model.id) || !listed.some((row) => row.id === model.id)) continue;
        const key = modelPickerModelKey(instanceId, model.id);
        const name = [
          cli.id === "codex" ? "Codex" : "Claude Code",
          model.label || model.id,
          candidate.label,
        ].join(", ");
        if (containsReviewCredential(name)) continue;
        choices.set(key, {
          engine: cli.id,
          channelId,
          agentId,
          key,
          id: model.id,
          name,
          profile,
          effort: effectiveEffort({ engine: cli.id, modelId: model.id, model }),
        });
      }
    }
  }
  review.verify();
  return [...choices.values()];
}

export async function verifyProviderChoices(review: Comparison, selected: ProviderChoice[]) {
  const available = await comparisonOptions(review, selected);
  for (const pick of selected) {
    const live = available.find((item) => item.key === pick.key);
    if (
      !live ||
      live.engine !== pick.engine ||
      live.id !== pick.id ||
      live.channelId !== pick.channelId ||
      live.agentId !== pick.agentId ||
      live.effort !== pick.effort ||
      live.name !== pick.name ||
      JSON.stringify(live.profile) !== JSON.stringify(pick.profile)
    )
      throw Error(
        "The selected local provider, agent or model changed. Review your choices again.",
      );
  }
}
