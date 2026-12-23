import { useCallback, useEffect, useState } from "react";
import { create } from "zustand";
import { invoke } from "@/native/invoke";
import { sendHostRequest, useRemoteDevicesStore } from "@/features/account";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { ProjectRequest, ProjectResponse, ProjectTarget } from "./project_access";
import type {
  LspEvent,
  LspInstallResult,
  LspLanguage,
  LspServerStatus,
} from "./editor_lsp_types";

/**
 * Misty's server relay enforces a 12 KiB argument cap per `host_command`.
 * Keep raw JSON chunks safely below 7.5 KiB so JSON escaping and envelope keys never exceed 12 KiB.
 */
export const RELAY_CHUNK_BYTES = 7500;

export class RemoteHostOfflineError extends Error {
  readonly remoteLabel: string;
  constructor(remoteLabel: string, detail?: string) {
    super(
      detail ??
        `${remoteLabel} is offline. Your typing stays safe on this computer and saving will wait until it reconnects.`,
    );
    this.name = "RemoteHostOfflineError";
    this.remoteLabel = remoteLabel;
  }
}

export function isOfflineError(error: unknown): boolean {
  if (error instanceof RemoteHostOfflineError) return true;
  const text = error instanceof Error ? error.message : String(error ?? "");
  return /offline|unreachable|connection refused|timed out|closed the connection|host is gone/i.test(
    text,
  );
}

/** Splits a string into UTF-8 safe slices each within `maxBytes` bytes. */
export function splitPayloadChunks(payload: string, maxBytes = RELAY_CHUNK_BYTES): string[] {
  if (!payload) return [""];
  const encoder = new TextEncoder();
  if (encoder.encode(payload).length <= maxBytes) return [payload];
  const chunks: string[] = [];
  let start = 0;
  while (start < payload.length) {
    let end = Math.min(payload.length, start + maxBytes);
    while (end > start && encoder.encode(payload.slice(start, end)).length > maxBytes) {
      end = Math.max(start + 1, Math.floor((start + end) / 2));
    }
    // Avoid splitting UTF-16 surrogate pairs across chunks.
    if (end < payload.length && end > start) {
      const code = payload.charCodeAt(end - 1);
      if (code >= 0xd800 && code <= 0xdbff) end -= 1;
    }
    if (end <= start) end = start + 1;
    chunks.push(payload.slice(start, end));
    start = end;
  }
  return chunks;
}

export interface SshHostProbe {
  remote: string;
  target: string;
  reachable: boolean;
  os: string | null;
  arch: string | null;
  hostInstalled: boolean;
  hostRunning: boolean;
  canInstall: boolean;
  installSummary: string;
  error: string | null;
}

export interface SshHostInstallResult {
  installed: boolean;
  running: boolean;
  message: string;
}

interface SshHealthState {
  probes: ReadonlyMap<string, SshHostProbe>;
  offlineRemotes: ReadonlySet<string>;
}

export const useSshHealthStore = create<SshHealthState>(() => ({
  probes: new Map(),
  offlineRemotes: new Set(),
}));

export function markSshRemoteOffline(remote: string, offline: boolean): void {
  useSshHealthStore.setState((state) => {
    const has = state.offlineRemotes.has(remote);
    if (has === offline) return state;
    const next = new Set(state.offlineRemotes);
    if (offline) next.add(remote);
    else next.delete(remote);
    return { offlineRemotes: next };
  });
}

export async function probeSshProjectHost(remote: string): Promise<SshHostProbe> {
  const probe = await invoke<SshHostProbe>("project_ssh_probe", { remote });
  useSshHealthStore.setState((state) => {
    const probes = new Map(state.probes);
    probes.set(remote, probe);
    const offlineRemotes = new Set(state.offlineRemotes);
    if (probe.reachable && probe.hostRunning) offlineRemotes.delete(remote);
    else offlineRemotes.add(remote);
    return { probes, offlineRemotes };
  });
  return probe;
}

export async function installSshProjectHost(remote: string): Promise<SshHostInstallResult> {
  const result = await invoke<SshHostInstallResult>("project_ssh_install_host", { remote });
  if (result.running) markSshRemoteOffline(remote, false);
  return result;
}

function assertDeviceOnline(deviceId: string): void {
  const devices = useRemoteDevicesStore.getState().devices;
  const match = devices.find((item) => item.id === deviceId);
  if (match && (!match.online || !match.remote_control)) {
    throw new RemoteHostOfflineError(match.name || deviceId);
  }
}

function makeTransferId(prefix: string): string {
  const rand =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID()
      : `${Date.now()}-${Math.random().toString(16).slice(2)}`;
  return `${prefix}-${rand}`;
}

/**
 * Executes a `ProjectRequest` on another computer running Misty over the signed server relay.
 * Never falls back to another computer if the target computer is offline.
 */
export async function sendDeviceProjectCall(
  deviceId: string,
  root: string,
  request: ProjectRequest,
): Promise<ProjectResponse> {
  assertDeviceOnline(deviceId);
  const requestJson = JSON.stringify(request);
  const chunks = splitPayloadChunks(requestJson);

  if (chunks.length === 1) {
    const res = await sendHostRequest<{ response: ProjectResponse }>(deviceId, "project.call", {
      root,
      request_json: requestJson,
    });
    return res.response;
  }

  const transferId = makeTransferId("proj");
  for (let index = 0; index < chunks.length; index++) {
    const res = await sendHostRequest<{
      accepted: boolean;
      complete: boolean;
      response?: ProjectResponse;
    }>(deviceId, "project.call.chunk", {
      root,
      transfer_id: transferId,
      index,
      total: chunks.length,
      chunk: chunks[index],
    });
    if (res.complete && res.response) return res.response;
  }
  throw new Error("Remote project call finished without returning a response.");
}

export async function sendDeviceLspStatus(
  deviceId: string,
  root: string,
  language: LspLanguage,
): Promise<LspServerStatus> {
  assertDeviceOnline(deviceId);
  return sendHostRequest<LspServerStatus>(deviceId, "project.lsp.status", { root, language });
}

export async function sendDeviceLspStart(
  deviceId: string,
  root: string,
  language: LspLanguage,
): Promise<LspServerStatus> {
  assertDeviceOnline(deviceId);
  return sendHostRequest<LspServerStatus>(deviceId, "project.lsp.start", { root, language });
}

export async function sendDeviceLspMessages(
  deviceId: string,
  root: string,
  language: LspLanguage,
  messages: readonly string[],
): Promise<void> {
  assertDeviceOnline(deviceId);
  const smallBatch: string[] = [];
  let smallBytes = 0;

  const flushSmall = async () => {
    if (smallBatch.length === 0) return;
    const batch = smallBatch.splice(0, smallBatch.length);
    smallBytes = 0;
    await sendHostRequest(deviceId, "project.lsp.send", { root, language, messages: batch });
  };

  for (const msg of messages) {
    const chunks = splitPayloadChunks(msg);
    if (chunks.length > 1) {
      await flushSmall();
      const transferId = makeTransferId("lsp");
      for (let index = 0; index < chunks.length; index++) {
        await sendHostRequest(deviceId, "project.lsp.send.chunk", {
          root,
          language,
          transfer_id: transferId,
          index,
          total: chunks.length,
          chunk: chunks[index],
        });
      }
      continue;
    }
    if (smallBytes + msg.length > RELAY_CHUNK_BYTES && smallBatch.length > 0) {
      await flushSmall();
    }
    smallBatch.push(msg);
    smallBytes += msg.length;
  }
  await flushSmall();
}

export async function pollDeviceLspEvents(
  deviceId: string,
  root: string,
  language: LspLanguage,
  max = 32,
): Promise<LspEvent[]> {
  assertDeviceOnline(deviceId);
  const res = await sendHostRequest<{ events: LspEvent[] }>(deviceId, "project.lsp.poll", {
    root,
    language,
    max,
  });
  return Array.isArray(res.events) ? res.events : [];
}

export async function sendDeviceLspStop(
  deviceId: string,
  root: string,
  language: LspLanguage,
): Promise<void> {
  await sendHostRequest(deviceId, "project.lsp.stop", { root, language });
}

export async function sendDeviceLspInstall(
  deviceId: string,
  root: string,
  language: LspLanguage,
): Promise<LspInstallResult> {
  assertDeviceOnline(deviceId);
  return sendHostRequest<LspInstallResult>(deviceId, "project.lsp.install", { root, language });
}

export interface RemoteTargetHealth {
  isRemote: boolean;
  kind: ProjectTarget["kind"];
  label: string;
  online: boolean;
  sshProbe: SshHostProbe | null;
  recheck(): Promise<void>;
}

/** Reactive health state for local, Misty computer, and SSH targets. */
export function useRemoteTargetHealth(target?: ProjectTarget): RemoteTargetHealth {
  const devices = useRemoteDevicesStore((s) => s.devices);
  const sshProbes = useSshHealthStore((s) => s.probes);
  const offlineRemotes = useSshHealthStore((s) => s.offlineRemotes);
  const [probing, setProbing] = useState(false);

  const sshRemote = target?.kind === "ssh" ? target.remote : null;
  const sshProbe = sshRemote ? (sshProbes.get(sshRemote) ?? null) : null;

  const recheck = useCallback(async () => {
    if (!target) return;
    if (target.kind === "device") {
      await useRemoteDevicesStore.getState().load();
      return;
    }
    if (target.kind === "ssh" && hasTauriInternals() && !probing) {
      setProbing(true);
      try {
        await probeSshProjectHost(target.remote);
      } catch {
        markSshRemoteOffline(target.remote, true);
      } finally {
        setProbing(false);
      }
    }
  }, [probing, target]);

  useEffect(() => {
    if (sshRemote && !sshProbe && hasTauriInternals()) {
      void probeSshProjectHost(sshRemote).catch(() => markSshRemoteOffline(sshRemote, true));
    }
  }, [sshProbe, sshRemote]);

  if (!target || target.kind === "local") {
    return {
      isRemote: false,
      kind: "local",
      label: "This computer",
      online: true,
      sshProbe: null,
      recheck,
    };
  }

  if (target.kind === "device") {
    const match = devices.find((item) => item.id === target.deviceId);
    const label = match?.name || target.deviceId;
    const online = match ? Boolean(match.online && match.remote_control) : true;
    return {
      isRemote: true,
      kind: "device",
      label,
      online,
      sshProbe: null,
      recheck,
    };
  }

  const online = sshProbe
    ? sshProbe.reachable && sshProbe.hostRunning && !offlineRemotes.has(target.remote)
    : !offlineRemotes.has(target.remote);

  return {
    isRemote: true,
    kind: "ssh",
    label: sshProbe?.remote || target.remote,
    online,
    sshProbe,
    recheck,
  };
}
