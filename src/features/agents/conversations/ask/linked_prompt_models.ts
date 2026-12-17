// Adapted from T3 Code resolvePromptLinkModelSelection (3230a8a3, MIT,
// © 2026 T3 Tools Inc.). Here the chosen private agent fixes the provider.
// Only its authorized, local, ready CLI can offer models for an unsent draft.
import { readDeviceHeaders } from "@/api/client/device_headers";
import {
  channelHostingAPI,
  resolveChannelDevice,
  useChannelDevicesStore,
} from "@/features/agents/channel-threads/channel_hosting";
import { listEngines, type EngineModel } from "@/features/agents/engines/engines_api";
import { OFFERED_ENGINES } from "@/features/engine-config/channels";
import { invoke } from "@/native/invoke";

export interface LinkedPromptModel {
  id: string;
  label: string;
}

export function linkedPromptEngine(engine?: string) {
  return OFFERED_ENGINES.find((id) => id === engine);
}

export async function privatePromptModels(
  target: { spaceId: string; channelId: string; engine?: string },
  account: string,
  checkOwner: () => void,
) {
  const engine = linkedPromptEngine(target.engine);
  if (!engine || engine === "gemini") return [];
  checkOwner();
  const { channelId, spaceId } = target;
  const [result, headers] = await Promise.all([
    channelHostingAPI.devices(spaceId, channelId),
    readDeviceHeaders(),
  ]);
  const here = headers["X-Misty-Device"];
  function local() {
    checkOwner();
    if (!here || (result.engine_id && result.engine_id !== engine)) return false;
    const picked = useChannelDevicesStore.getState().pickedByChannel[channelId];
    const decision = resolveChannelDevice(result, picked, here);
    return (
      decision.status === "selected" &&
      decision.device.is_own &&
      decision.device.owner_user_id === account &&
      decision.device.id === here
    );
  }
  if (!local()) return [];
  const installed = (await listEngines()).some((row) => row.id === engine && row.installed);
  if (!local() || !installed) return [];
  // Omit user-entered model aliases. The link has no authority to pass a
  // provider, model, executable, custom endpoint or prompt into native code.
  const models = await invoke<EngineModel[]>("engine_models", { engine });
  if (!local()) return [];
  const unique = new Map<string, LinkedPromptModel>();
  for (const { id, label } of models) {
    if (id && id.trim() && !unique.has(id)) unique.set(id, { id, label: label?.trim() || id });
  }
  return [...unique.values()];
}
