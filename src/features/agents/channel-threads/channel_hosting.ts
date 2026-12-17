import { create } from "zustand";
import { readDeviceHeaders } from "@/api/client/device_headers";
import { sendRealtimeMessage } from "@/api/realtime/realtime_extras";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";
import { createPort } from "@/shared/lib/seams";
import { isMobileApp } from "@/shared/platform/mobile";

export const deviceReadinessProbePort =
  createPort<() => Promise<string[]>>("device-readiness-probe");

export type HostingMode = "accept_edits" | "supervised";

export interface ChannelDevice {
  id: string;
  name: string;
  owner_user_id: string;
  owner_name: string;
  platform: string;
  online: boolean;
  take_runs: boolean;
  hosting_mode: HostingMode;
  ready: boolean;
  reason?: string;
  is_default: boolean;
  is_own: boolean;
}

export interface ChannelDevicesResult {
  default_device_id?: string;
  engine_id?: string;
  devices: ChannelDevice[];
}

export type DeviceRoutingDecision =
  | { status: "selected"; device: ChannelDevice }
  | { status: "needs_device"; readyDevices: ChannelDevice[] }
  | { status: "none" };

export function resolveChannelDevice(
  result: ChannelDevicesResult,
  pickedDeviceId?: string | null,
  ownDeviceId?: string | null,
): DeviceRoutingDecision {
  const devices = result.devices ?? [];
  const ready = devices.filter((d) => d.ready);

  // 1. The device the person picked.
  if (pickedDeviceId) {
    const picked = devices.find((d) => d.id === pickedDeviceId);
    if (picked?.ready) return { status: "selected", device: picked };
  }

  // 2. Else the channel's default device, if ready.
  if (result.default_device_id) {
    const def = devices.find((d) => d.id === result.default_device_id);
    if (def?.ready) return { status: "selected", device: def };
  } else {
    // 3. Else, with no default set: your own computer if ready.
    const own = ownDeviceId
      ? devices.find((d) => d.id === ownDeviceId && d.is_own && d.ready)
      : devices.find((d) => d.is_own && d.ready);
    if (own) return { status: "selected", device: own };
  }

  // 4. Else list the ready devices and ask; with none, the message waits in the queue.
  if (ready.length > 0) {
    return { status: "needs_device", readyDevices: ready };
  }
  return { status: "none" };
}

export function deviceDisplayLabel(device: ChannelDevice): string {
  if (device.is_own) return device.name || "this device";
  const owner = device.owner_name || "Member";
  return `${owner}'s ${device.name || "device"}`;
}

async function hostingRequest<T>(path: string, method = "GET", body?: unknown): Promise<T> {
  const headers = new Headers(await readDeviceHeaders());
  return spacesGateway.get().spaceRequest<T>(path, {
    method,
    headers,
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });
}

const channelBase = (spaceId: string, channelId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(channelId)}`;

export const channelHostingAPI = {
  devices: (spaceId: string, channelId: string) =>
    hostingRequest<ChannelDevicesResult>(`${channelBase(spaceId, channelId)}/devices`),
  setHosting: (
    spaceId: string,
    channelId: string,
    body: { device_id?: string; take_runs: boolean; hosting_mode: HostingMode },
  ) =>
    hostingRequest<ChannelDevicesResult>(`${channelBase(spaceId, channelId)}/hosting`, "PUT", body),
  setDefaultDevice: (spaceId: string, channelId: string, deviceId: string) =>
    hostingRequest<ChannelDevicesResult>(
      `${channelBase(spaceId, channelId)}/default-device`,
      "PUT",
      { device_id: deviceId },
    ),
};

interface ChannelDevicesState {
  localDeviceId?: string;
  byChannel: Record<string, ChannelDevicesResult>;
  pickedByChannel: Record<string, string | undefined>;
  load: (spaceId: string, channelId: string) => Promise<ChannelDevicesResult>;
  setPicked: (channelId: string, deviceId: string | undefined) => void;
  setResult: (channelId: string, result: ChannelDevicesResult) => void;
  hostingModeFor: (channelId: string, ownDeviceId?: string | null) => HostingMode;
}

export const useChannelDevicesStore = create<ChannelDevicesState>((set, get) => ({
  byChannel: {},
  pickedByChannel: {},
  async load(spaceId, channelId) {
    const [result, headers] = await Promise.all([
      channelHostingAPI.devices(spaceId, channelId),
      readDeviceHeaders(),
    ]);
    set((state) => ({
      localDeviceId: isMobileApp() ? undefined : headers["X-Misty-Device"],
      byChannel: { ...state.byChannel, [channelId]: result },
    }));
    return result;
  },
  setPicked(channelId, deviceId) {
    set((state) => ({ pickedByChannel: { ...state.pickedByChannel, [channelId]: deviceId } }));
  },
  setResult(channelId, result) {
    set((state) => ({ byChannel: { ...state.byChannel, [channelId]: result } }));
  },
  hostingModeFor(channelId, ownDeviceId) {
    const devices = get().byChannel[channelId]?.devices ?? [];
    const own = ownDeviceId
      ? devices.find((d) => d.id === ownDeviceId && d.is_own)
      : devices.find((d) => d.is_own);
    return own?.hosting_mode ?? "supervised";
  },
}));

export interface HostedRunInfo {
  threadId: string;
  promptId?: string;
  channelId: string;
  spaceId: string;
  requesterUserId: string;
  requesterName: string;
  agentName: string;
  startedAt: number;
}

interface HostedRunsState {
  runs: Record<string, HostedRunInfo>;
  add: (run: HostedRunInfo) => void;
  remove: (threadId: string) => void;
}

export const useHostedRunsStore = create<HostedRunsState>((set) => ({
  runs: {},
  add(run) {
    set((state) => ({ runs: { ...state.runs, [run.threadId]: run } }));
  },
  remove(threadId) {
    set((state) => {
      const next = { ...state.runs };
      delete next[threadId];
      return { runs: next };
    });
  },
}));

let lastPublishedEnginesKey = "";

export async function publishDeviceReadiness(force = false): Promise<void> {
  if (isMobileApp()) {
    if (force || lastPublishedEnginesKey !== "__mobile__") {
      lastPublishedEnginesKey = "__mobile__";
      sendRealtimeMessage({ type: "device.readiness", engines: [] });
    }
    return;
  }
  try {
    const probe = deviceReadinessProbePort.maybe();
    const readyEngines = probe ? (await probe()).sort() : [];
    const key = readyEngines.join(",");
    if (!force && key === lastPublishedEnginesKey) return;
    lastPublishedEnginesKey = key;
    sendRealtimeMessage({ type: "device.readiness", engines: readyEngines });
  } catch {
    return;
  }
}

export function resetPublishedReadiness(): void {
  lastPublishedEnginesKey = "";
}
