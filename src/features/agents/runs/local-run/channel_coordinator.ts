import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  isAPISessionTransitioning,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { currentProfile, spaceWindow, spacesSnapshot } from "@/features/app-windows";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { invoke } from "@/native/invoke";
import type { AgentDeviceSnapshot } from "@/features/agents/personal/agent_scope";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_types";

// This record is local run metadata, never an authorization token. The native
// host independently validates the live parent, window and online device.
export interface CoordinatorOrigin {
  account: string;
  session: number;
  profile: string;
  windowLabel: string;
  device: string;
  space: string;
  channel: string;
  thread: string;
  agent: string;
}

export function currentCoordinator(origin: CoordinatorOrigin) {
  return (
    !isAPISessionTransitioning() &&
    readAPISessionGeneration() === origin.session &&
    readAPIAccountId() === origin.account &&
    agentAccountId() === origin.account &&
    currentProfile().id === origin.profile &&
    getCurrentWindow().label === origin.windowLabel &&
    spaceWindow().spaceId === origin.space &&
    spacesSnapshot().spaces.some((space) => space.id === origin.space)
  );
}

export async function onlineCoordinator(origin: CoordinatorOrigin) {
  if (!currentCoordinator(origin)) return false;
  const snapshot = await invoke<AgentDeviceSnapshot>("agents_device_snapshot").catch(() => null);
  return (
    snapshot?.device?.status === "online" &&
    snapshot.device.id === origin.device &&
    currentCoordinator(origin)
  );
}

export async function channelCoordinator(input: AiInvocationRequest) {
  const {
    originDeviceId: device,
    windowLabel,
    spaceId: space,
    channelId: channel,
    conversationId: thread,
    agentId: agent,
  } = input;
  const account = agentAccountId();
  if (
    !device ||
    !account ||
    !space ||
    !channel ||
    !thread ||
    !agent ||
    !windowLabel ||
    input.hosted ||
    input.delegatedFrom ||
    input.parentRunId ||
    input.trigger !== "message" ||
    input.executionMode !== "user"
  )
    return;
  const origin = {
    account,
    session: readAPISessionGeneration(),
    profile: input.profile ?? currentProfile().id,
    windowLabel,
    device,
    space,
    channel,
    thread,
    agent,
  };
  return (await onlineCoordinator(origin)) ? origin : undefined;
}
