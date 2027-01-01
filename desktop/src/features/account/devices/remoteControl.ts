import {
  createHostConnection,
  hostMessageTypes,
  type HostConnectionPort,
  type HostStreamHandlers,
} from "@misty/agent-kit/host/hostConnection";
import type { HostStreamHandle } from "@misty/agent-kit/host/hostTypes";
import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
import { resolveAPIBase } from "@api/deployment/api";
import {
  onRealtimeConnection,
  onRealtimeMessage,
  realtimeConnectionId,
  sendRealtimeMessage,
} from "@api/realtime/realtimeExtras";
import type { DeviceCapabilitiesRow } from "@misty/core/devices/deviceRows";
import { accountAPI } from "@features/account/api/api";
import type { AccountDeviceRow } from "@features/account/api/accountTypes";
import { accountResets } from "@features/account/accountSeams";
import { errorText } from "@shared/lib/format";

export interface RemoteAuditEntry {
  at_ms: number;
  from_device_id: string;
  op: string;
  subject: string;
  outcome: string;
  detail: string;
}

interface RemoteDevicesState {
  devices: AccountDeviceRow[];
  loaded: boolean;
  error: string;
  load: () => Promise<AccountDeviceRow[]>;
  makeMain: (id: string) => Promise<void>;
  applyPresence: (
    deviceId: string,
    online: boolean,
    remoteControl?: boolean,
    hostOnline?: boolean,
    capabilities?: DeviceCapabilitiesRow,
  ) => void;
  applyMain: (deviceId: string) => void;
  reset: () => void;
}

let installed = false;
let loading: Promise<AccountDeviceRow[]> | null = null;
let accountGeneration = 0;

export function isComputer(device: AccountDeviceRow): boolean {
  const platform = device.platform.toLowerCase();
  return platform === "macos" || platform === "windows" || platform === "linux";
}

/**
 * Returns computer devices in their original order (never ranked or reordered).
 */
export function computerDevicesOf(devices: AccountDeviceRow[]): AccountDeviceRow[] {
  return devices.filter(isComputer);
}

export const useRemoteDevicesStore = create<RemoteDevicesState>((set, get) => ({
  devices: [],
  loaded: false,
  error: "",
  load: () => {
    const generation = accountGeneration;
    return (loading ??= accountAPI
      .devices()
      .then(({ devices }) => {
        if (accountGeneration !== generation) return [];
        const normalized = devices.map((device) => ({
          ...device,
          main: Boolean(device.main),
        }));
        set({ devices: normalized, loaded: true, error: "" });
        return normalized;
      })
      .catch((error: unknown) => {
        if (accountGeneration !== generation) return [];
        set({ loaded: true, error: errorText(error) });
        return get().devices;
      })
      .finally(() => {
        if (accountGeneration === generation) loading = null;
      }));
  },
  makeMain: async (id) => {
    const generation = accountGeneration;
    const updated = await accountAPI.makeMainDevice(id);
    if (accountGeneration !== generation) return;
    set((state) => ({
      devices: state.devices.map((device) =>
        device.id === updated.id
          ? { ...device, ...updated, main: true }
          : { ...device, main: false },
      ),
    }));
  },
  applyPresence: (deviceId, online, remoteControl, hostOnline, capabilities) => {
    set((state) => ({
      devices: state.devices.map((device) => {
        if (device.id !== deviceId) return device;
        const incomingTs =
          typeof capabilities?.updated_at_ms === "number" ? capabilities.updated_at_ms : 0;
        const existingTs =
          typeof device.capabilities?.updated_at_ms === "number"
            ? device.capabilities.updated_at_ms
            : 0;
        const acceptCaps = capabilities !== undefined && incomingTs >= existingTs;
        return {
          ...device,
          online,
          ...(hostOnline === undefined ? {} : { host_online: hostOnline }),
          ...(remoteControl === undefined ? {} : { remote_control: remoteControl }),
          ...(acceptCaps ? { capabilities } : {}),
        };
      }),
    }));
  },
  applyMain: (deviceId) => {
    set((state) => ({
      devices: state.devices.map((device) => ({ ...device, main: device.id === deviceId })),
    }));
  },
  reset: () => {
    accountGeneration++;
    loading = null;
    set({ devices: [], loaded: false, error: "" });
  },
}));

export const useHostsStore = useRemoteDevicesStore;

/** Signs what this device asks of a computer, so that computer knows who asks. */
export const signHostRequest: HostConnectionPort["sign"] = async ({
  requestId,
  targetDeviceId,
  op,
  args,
}) =>
  invoke<string>("auth_host_proof", {
    apiBase: await resolveAPIBase(),
    requestId,
    targetDeviceId,
    op,
    args,
  });

const connection = createHostConnection({ send: sendRealtimeMessage, sign: signHostRequest });

export function installRemoteControlRealtime(): void {
  if (installed) return;
  installed = true;
  let current = realtimeConnectionId();
  onRealtimeConnection((next) => {
    const previous = current;
    current = next;
    // Relay stream IDs belong to a single connection. An old viewer must
    // explicitly reattach before it can send input through a replacement.
    if (previous) connection.disconnect("disconnected");
  });
  onRealtimeMessage("device.presence", (message) => {
    const deviceId = typeof message.device_id === "string" ? message.device_id : "";
    if (!deviceId) return;
    const online = Boolean(message.online);
    const hostOnline = typeof message.host_online === "boolean" ? message.host_online : undefined;
    const remoteControl =
      typeof message.remote_control === "boolean" ? message.remote_control : undefined;
    const capabilities =
      message.capabilities &&
      typeof message.capabilities === "object" &&
      !Array.isArray(message.capabilities)
        ? (message.capabilities as DeviceCapabilitiesRow)
        : undefined;
    const store = useRemoteDevicesStore.getState();
    const known = store.devices.some((device) => device.id === deviceId);
    store.applyPresence(deviceId, online, remoteControl, hostOnline, capabilities);
    if (!known && online) void store.load();
  });
  onRealtimeMessage("device.main", (message) => {
    const deviceId = typeof message.device_id === "string" ? message.device_id : "";
    if (deviceId) useRemoteDevicesStore.getState().applyMain(deviceId);
  });
  for (const type of hostMessageTypes) onRealtimeMessage(type, connection.receive);
}

export async function sendHostRequest<T = unknown>(
  targetDeviceId: string,
  op: string,
  args: Record<string, unknown> = {},
): Promise<T> {
  installRemoteControlRealtime();
  return connection.request<T>(targetDeviceId, op, args);
}

export async function openHostStream<TInitial = unknown, TEvent = unknown>(
  targetDeviceId: string,
  op: string,
  args: Record<string, unknown>,
  handlers: HostStreamHandlers<TEvent>,
): Promise<HostStreamHandle<TInitial>> {
  installRemoteControlRealtime();
  return connection.stream<TInitial, TEvent>(targetDeviceId, op, args, handlers);
}

accountResets.listen(() => {
  connection.disconnect("signed_out");
  useRemoteDevicesStore.getState().reset();
});
