import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
import { resolveAPIBase } from "@/api/deployment/api";
import { onRealtimeMessage, sendRealtimeMessage } from "@/api/realtime/realtime_extras";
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

export interface HostStatusResult {
  remote_control: boolean;
  running: number;
  waiting: number;
  terminals: number;
  engines: number;
}

interface RemoteDevicesState {
  devices: AccountDeviceRow[];
  loaded: boolean;
  error: string;
  load: () => Promise<AccountDeviceRow[]>;
  makeMain: (id: string) => Promise<void>;
  applyPresence: (deviceId: string, online: boolean, remoteControl?: boolean) => void;
  applyMain: (deviceId: string) => void;
  reset: () => void;
}

interface PendingRequest {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
  timer: ReturnType<typeof setTimeout>;
}

const REQUEST_TIMEOUT_MS = 30_000;
const pending = new Map<string, PendingRequest>();
let installed = false;
let loading: Promise<AccountDeviceRow[]> | null = null;

function randomRequestId(): string {
  const bytes = new Uint8Array(18);
  crypto.getRandomValues(bytes);
  let out = "req_";
  for (const byte of bytes) out += byte.toString(16).padStart(2, "0");
  return out;
}

function isComputer(device: AccountDeviceRow): boolean {
  const platform = device.platform.toLowerCase();
  return platform === "macos" || platform === "windows";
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

export function mainComputerOf(devices: AccountDeviceRow[]): AccountDeviceRow | undefined {
  const computers = computerDevicesOf(devices);
  return computers.find((device) => device.is_main) ?? computers[0];
}

export const useRemoteDevicesStore = create<RemoteDevicesState>((set, get) => ({
  devices: [],
  loaded: false,
  error: "",
  load: () =>
    (loading ??= accountAPI
      .devices()
      .then(({ devices }) => {
        const next = sortDevices(devices);
        set({ devices: next, loaded: true, error: "" });
        return next;
      })
      .catch((error: unknown) => {
        set({ loaded: true, error: errorText(error) });
        return get().devices;
      })
      .finally(() => {
        loading = null;
      })),
  makeMain: async (id) => {
    const updated = await accountAPI.makeMainDevice(id);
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
  reset: () => set({ devices: [], loaded: false, error: "" }),
}));

export function installRemoteControlRealtime(): void {
  if (installed) return;
  installed = true;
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
  onRealtimeMessage("host.answer", (message) => {
    const requestId = typeof message.request_id === "string" ? message.request_id : "";
    const waiting = pending.get(requestId);
    if (!waiting) return;
    pending.delete(requestId);
    clearTimeout(waiting.timer);
    if (message.ok === true) {
      waiting.resolve(message.result);
    } else {
      const failure = message.error as { code?: string; message?: string } | undefined;
      waiting.reject(new Error(failure?.message || failure?.code || "Remote request failed."));
    }
  });
  onRealtimeMessage("host.unavailable", (message) => {
    const requestId = typeof message.request_id === "string" ? message.request_id : "";
    const waiting = pending.get(requestId);
    if (!waiting) return;
    pending.delete(requestId);
    clearTimeout(waiting.timer);
    const reason = typeof message.reason === "string" ? message.reason : "unavailable";
    const words =
      reason === "asleep"
        ? "That computer is asleep."
        : reason === "off"
          ? "Remote control is off on that computer."
          : "That computer is not reachable right now.";
    waiting.reject(new Error(words));
  });
}

export async function sendHostRequest<T = unknown>(
  targetDeviceId: string,
  op: string,
  args: Record<string, unknown> = {},
): Promise<T> {
  installRemoteControlRealtime();
  const requestId = randomRequestId();
  const serializedArgs = JSON.stringify(args);
  const apiBase = resolveAPIBase();
  const proof = await invoke<string>("auth_host_proof", {
    apiBase,
    requestId,
    targetDeviceId,
    op,
    args: serializedArgs,
  });
  return new Promise<T>((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(requestId);
      reject(new Error("That computer did not answer in time."));
    }, REQUEST_TIMEOUT_MS);
    pending.set(requestId, {
      resolve: (value) => resolve(value as T),
      reject,
      timer,
    });
    const sent = sendRealtimeMessage({
      type: "host.request",
      request_id: requestId,
      target_device_id: targetDeviceId,
      op,
      args,
      proof,
    });
    if (!sent) {
      clearTimeout(timer);
      pending.delete(requestId);
      reject(new Error("Misty is not connected to the server right now."));
    }
  });
}

accountResets.listen(() => {
  loading = null;
  for (const [, waiting] of pending) {
    clearTimeout(waiting.timer);
    waiting.reject(new Error("Signed out."));
  }
  pending.clear();
  useRemoteDevicesStore.getState().reset();
});
