import {
  createHostConnection,
  hostMessageTypes,
  type HostStreamHandlers,
} from "@misty/work/host/host_connection";
import type { HostStreamHandle } from "@misty/work/host/host_types";
import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
import { resolveAPIBase } from "@/api/deployment/api";
import {
  onRealtimeConnection,
  onRealtimeMessage,
  realtimeConnectionId,
  sendRealtimeMessage,
} from "@/api/realtime/realtime_extras";
import { accountAPI } from "@/features/account/api/api";
import type { AccountDeviceRow } from "@/features/account/api/account_types";
import { accountResets } from "@/features/account/account_seams";
import { errorText } from "@/shared/lib/format";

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
  activeHostId: string;
  loaded: boolean;
  error: string;
  load: () => Promise<AccountDeviceRow[]>;
  makeMain: (id: string) => Promise<void>;
  setActiveHost: (id: string) => void;
  applyPresence: (deviceId: string, online: boolean, remoteControl?: boolean) => void;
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

function sortDevices(devices: AccountDeviceRow[]): AccountDeviceRow[] {
  return [...devices].sort(
    (a, b) =>
      Number(b.is_main) - Number(a.is_main) ||
      Number(b.online) - Number(a.online) ||
      a.name.localeCompare(b.name),
  );
}

export function computerDevicesOf(devices: AccountDeviceRow[]): AccountDeviceRow[] {
  return sortDevices(devices.filter(isComputer));
}

export const useRemoteDevicesStore = create<RemoteDevicesState>((set, get) => ({
  devices: [],
  activeHostId: "",
  loaded: false,
  error: "",
  load: () => {
    const generation = accountGeneration;
    return (loading ??= accountAPI
      .devices()
      .then(({ devices }) => {
        if (accountGeneration !== generation) return [];
        const next = sortDevices(devices);
        set({ devices: next, loaded: true, error: "" });
        return next;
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
      devices: sortDevices(
        state.devices.map((device) =>
          device.id === updated.id
            ? { ...device, ...updated, is_main: true }
            : { ...device, is_main: false },
        ),
      ),
    }));
  },
  setActiveHost: (id) => set({ activeHostId: id }),
  applyPresence: (deviceId, online, remoteControl) => {
    set((state) => ({
      devices: sortDevices(
        state.devices.map((device) =>
          device.id === deviceId
            ? {
                ...device,
                online,
                ...(remoteControl === undefined ? {} : { remote_control: remoteControl }),
              }
            : device,
        ),
      ),
    }));
  },
  applyMain: (deviceId) => {
    set((state) => ({
      devices: sortDevices(
        state.devices.map((device) => ({ ...device, is_main: device.id === deviceId })),
      ),
    }));
  },
  reset: () => {
    accountGeneration++;
    loading = null;
    set({ devices: [], activeHostId: "", loaded: false, error: "" });
  },
}));

export const useHostsStore = useRemoteDevicesStore;

const connection = createHostConnection({
  send: sendRealtimeMessage,
  sign: ({ requestId, targetDeviceId, op, args }) =>
    invoke<string>("auth_host_proof", {
      apiBase: resolveAPIBase(),
      requestId,
      targetDeviceId,
      op,
      args,
    }),
});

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
    const remoteControl =
      typeof message.remote_control === "boolean" ? message.remote_control : undefined;
    useRemoteDevicesStore.getState().applyPresence(deviceId, online, remoteControl);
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
