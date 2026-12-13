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
  folders?: string[];
}

export interface HostRunInfo {
  run_id: string;
  state: string;
  engine?: string | null;
  agent?: string | null;
  thread?: { space: string; channel: string; thread: string } | null;
  request?: string | null;
  started_at_ms: number;
}

export interface HostEngineSession {
  session: string;
  run_id: string;
  engine: string;
  folder?: string | null;
  open_turn?: string | null;
  waiting: string[];
  request?: string | null;
}

export interface HostRunsResult {
  runs: HostRunInfo[];
  engines: HostEngineSession[];
}

export interface HostTerminalInfo {
  id: string;
  title?: string | null;
  folder?: string;
  seq: number;
  created?: boolean;
  running?: boolean;
}

export interface HostFolderEntry {
  name: string;
  kind: "dir" | "file" | "link" | "other";
}

export interface HostFolderListResult {
  entries: HostFolderEntry[];
}

export interface HostFolderReadResult {
  text: string;
  truncated: boolean;
}

export interface HostChangesResult {
  git: {
    repo_name: string;
    branch?: string | null;
    ahead?: number | null;
    behind?: number | null;
  } | null;
  files: { status: string; path: string }[];
  diff: string;
  truncated: boolean;
}

export interface HostSubscribeInitial {
  status: HostStatusResult;
  runs: HostRunsResult;
  terminals: HostTerminalInfo[];
}

export type HostStreamEvent =
  | { event: "runs.changed"; running: number; waiting: number; runs: HostRunsResult }
  | {
      event: "terminal.state";
      id: string;
      agent?: string | null;
      state: string;
      title?: string | null;
      cwd?: string | null;
    }
  | { event: "terminal.closed"; id: string; code?: number | null }
  | { event: "run.interrupted"; run_id: string };

export type TerminalStreamEvent =
  | { event: "snapshot"; id: string; terminal_seq: number; data: string }
  | { event: "output"; id: string; terminal_seq: number; data: string }
  | {
      event: "state";
      id: string;
      agent?: string | null;
      state: string;
      title?: string | null;
      cwd?: string | null;
    }
  | { event: "closed"; id: string; code?: number | null };

export interface HostStreamHandle<TInitial> {
  initial: TInitial;
  streamId: string;
  close: () => void;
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

interface PendingRequest {
  resolve: (value: { result: unknown; streamId?: string }) => void;
  reject: (error: Error) => void;
  timer: ReturnType<typeof setTimeout>;
}

interface StreamSubscription {
  nextSeq: number;
  buffered: Map<number, unknown>;
  onData: (data: unknown) => void;
  onClose?: (reason: string) => void;
}

const REQUEST_TIMEOUT_MS = 30_000;
const pending = new Map<string, PendingRequest>();
const streams = new Map<string, StreamSubscription>();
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

export function activeHostOf(
  devices: AccountDeviceRow[],
  activeHostId?: string,
): AccountDeviceRow | undefined {
  const computers = computerDevicesOf(devices);
  if (activeHostId) {
    const picked = computers.find((device) => device.id === activeHostId);
    if (picked) return picked;
  }
  return mainComputerOf(devices);
}

export const useRemoteDevicesStore = create<RemoteDevicesState>((set, get) => ({
  devices: [],
  activeHostId: "",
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
  reset: () => set({ devices: [], activeHostId: "", loaded: false, error: "" }),
}));

export const useHostsStore = useRemoteDevicesStore;

function deliverOrdered(sub: StreamSubscription, seq: number, data: unknown) {
  if (seq < sub.nextSeq) return;
  if (seq === sub.nextSeq) {
    sub.onData(data);
    sub.nextSeq += 1;
    while (sub.buffered.has(sub.nextSeq)) {
      const next = sub.buffered.get(sub.nextSeq);
      sub.buffered.delete(sub.nextSeq);
      sub.onData(next);
      sub.nextSeq += 1;
    }
    return;
  }
  sub.buffered.set(seq, data);
}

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
      const streamId = typeof message.stream_id === "string" ? message.stream_id : undefined;
      waiting.resolve({ result: message.result, streamId });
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
  onRealtimeMessage("host.stream", (message) => {
    const streamId = typeof message.stream_id === "string" ? message.stream_id : "";
    const sub = streams.get(streamId);
    if (!sub) return;
    const seq = typeof message.seq === "number" ? message.seq : sub.nextSeq;
    deliverOrdered(sub, seq, message.data);
  });
  onRealtimeMessage("host.stream_close", (message) => {
    const streamId = typeof message.stream_id === "string" ? message.stream_id : "";
    const sub = streams.get(streamId);
    if (!sub) return;
    streams.delete(streamId);
    const reason = typeof message.reason === "string" ? message.reason : "closed";
    sub.onClose?.(reason);
  });
}

async function rawHostRequest(
  targetDeviceId: string,
  op: string,
  args: Record<string, unknown>,
): Promise<{ result: unknown; streamId?: string }> {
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
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(requestId);
      reject(new Error("That computer did not answer in time."));
    }, REQUEST_TIMEOUT_MS);
    pending.set(requestId, { resolve, reject, timer });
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

export async function sendHostRequest<T = unknown>(
  targetDeviceId: string,
  op: string,
  args: Record<string, unknown> = {},
): Promise<T> {
  const { result } = await rawHostRequest(targetDeviceId, op, args);
  return result as T;
}

export async function openHostStream<TInitial = unknown, TEvent = unknown>(
  targetDeviceId: string,
  op: string,
  args: Record<string, unknown>,
  handlers: {
    onData: (event: TEvent) => void;
    onClose?: (reason: string) => void;
  },
): Promise<HostStreamHandle<TInitial>> {
  const { result, streamId } = await rawHostRequest(targetDeviceId, op, args);
  if (!streamId) {
    throw new Error("The host did not open a stream for this request.");
  }
  streams.set(streamId, {
    nextSeq: 1,
    buffered: new Map(),
    onData: (data) => handlers.onData(data as TEvent),
    onClose: handlers.onClose,
  });
  const close = () => {
    if (!streams.delete(streamId)) return;
    sendRealtimeMessage({ type: "host.stream_close", stream_id: streamId });
  };
  return { initial: result as TInitial, streamId, close };
}

accountResets.listen(() => {
  loading = null;
  for (const [, waiting] of pending) {
    clearTimeout(waiting.timer);
    waiting.reject(new Error("Signed out."));
  }
  pending.clear();
  for (const [, sub] of streams) {
    sub.onClose?.("signed_out");
  }
  streams.clear();
  useRemoteDevicesStore.getState().reset();
});
