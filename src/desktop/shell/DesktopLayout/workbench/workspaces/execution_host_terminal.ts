import { getCurrentWebview } from "@tauri-apps/api/webview";
import { computerDevicesOf, useRemoteDevicesStore } from "@/features/account";
import {
  closePairedShell,
  connectPairedShell,
  isPairedHerdr,
  openPairedShell,
  TERMINAL_CLOSED_EVENT,
  TERMINAL_GONE,
  TERMINAL_OUTPUT_EVENT,
  type PairedShell,
  type TerminalOutputChunk,
} from "@/features/agents";
import { invoke } from "@/native/invoke";
import { cloudVMTarget, getCachedCloudVM } from "@/desktop/shell/DesktopLayout/workbench/cloud_vms";
import {
  getRepositoryRegistry,
  normalizeRepositoryPath,
  useRepositoryRegistry,
  type LocalRepositoryEntry,
} from "@/desktop/shell/DesktopLayout/workbench/repository_registry";

export interface RemoteAttachResult {
  id: string;
  name: string;
  target: string;
  command: string;
  folder: string;
  bridged: boolean;
  session: string;
}

export interface ParsedPairedTarget {
  machineId: string;
  id: string;
  folder: string;
}

export type SshBridgePeer = ReturnType<typeof connectPairedShell> & {
  /** Indicates this session routes through the local desktop's SSH bridge process. */
  dependsOnLocalBridge: true;
  bridgeTarget: string;
};

export type ExecutionPeerConnector = {
  connectPeer: (
    write: (bytes: Uint8Array, reset: boolean) => void,
    interrupt: (error: unknown) => void,
  ) => ReturnType<typeof connectPairedShell>;
  pairedHerdr: boolean;
  dependsOnLocalBridge?: boolean;
};

function formatSshBridgeError(error: unknown, hostLabel?: string): Error {
  const raw = error instanceof Error ? error.message : String(error ?? "");
  const lower = raw.toLowerCase();
  const targetSuffix = hostLabel ? ` (${hostLabel})` : "";
  if (
    lower.includes("remote host identification has changed") ||
    lower.includes("host key verification failed") ||
    lower.includes("known_hosts") ||
    lower.includes("host key")
  ) {
    return new Error(
      `SSH host identity check failed${targetSuffix}: ${raw || "host key could not be verified."}`,
    );
  }
  if (
    lower.includes("timed out") ||
    lower.includes("connection refused") ||
    lower.includes("could not resolve") ||
    lower.includes("no route to host") ||
    lower.includes("network is unreachable") ||
    lower.includes("has closed") ||
    lower.includes("offline") ||
    lower.includes("disconnected")
  ) {
    return new Error(
      `SSH host is offline or unreachable via the local desktop bridge${targetSuffix}: ${raw || "connection failed."}`,
    );
  }
  return error instanceof Error ? error : new Error(raw || "SSH bridge connection failed.");
}

function matchExecutionHostId(repos: readonly LocalRepositoryEntry[], folder?: string): string {
  const normalized = folder ? normalizeRepositoryPath(folder) : "";
  if (!normalized) return "local";
  let best: LocalRepositoryEntry | undefined;
  for (const repo of repos) {
    const repoPath = normalizeRepositoryPath(repo.path);
    if (!repoPath) continue;
    const exact = normalized === repoPath;
    const ancestor = normalized.startsWith(`${repoPath}/`);
    if (!exact && !ancestor) continue;
    if (!best || repoPath.length > normalizeRepositoryPath(best.path).length) {
      best = repo;
    }
  }
  return best?.executionHostId || "local";
}

export function resolveExecutionHostId(scope: string, folder?: string): string {
  return matchExecutionHostId(getRepositoryRegistry(scope), folder);
}

export function useExecutionHostId(scope: string | undefined, folder?: string): string {
  const repos = useRepositoryRegistry(scope);
  return matchExecutionHostId(repos, folder);
}

export function isSshBridgeTarget(target?: string): boolean {
  return Boolean(target && target.startsWith("bridge-"));
}

export function encodePairedTarget(shell: Pick<PairedShell, "machine" | "id" | "folder">): string {
  return `paired:${encodeURIComponent(shell.machine.id)}:${encodeURIComponent(shell.id)}:${encodeURIComponent(shell.folder)}`;
}

export function parsePairedTarget(target?: string): ParsedPairedTarget | null {
  if (!target || !target.startsWith("paired:")) return null;
  const parts = target.split(":");
  if (parts.length !== 4) return null;
  try {
    const machineId = decodeURIComponent(parts[1] ?? "").trim();
    const id = decodeURIComponent(parts[2] ?? "").trim();
    const folder = decodeURIComponent(parts[3] ?? "").trim();
    if (!machineId || !id || !folder) return null;
    return { machineId, id, folder };
  } catch {
    return null;
  }
}

export async function openExecutionHostTerminal(
  scope: string,
  hostId: string,
  folder?: string,
): Promise<{ id: string; title: string }> {
  if (hostId.startsWith("ssh:")) {
    const name = hostId.slice(4).trim();
    if (!name) throw new Error("Choose a valid SSH host.");
    let result: RemoteAttachResult;
    try {
      result = await invoke<RemoteAttachResult>("host_remote_attach", {
        name,
        folder: folder?.trim() || null,
        cols: 100,
        rows: 30,
        useBridge: true,
      });
    } catch (error) {
      throw formatSshBridgeError(error, name);
    }
    if (!result.bridged) {
      throw new Error("Remote host bridge is required for SSH execution tabs.");
    }
    return { id: result.id, title: `SSH: ${result.name}` };
  }

  if (hostId.startsWith("cloud:")) {
    const vmId = hostId.slice(6).trim();
    const cached = vmId ? getCachedCloudVM(vmId) : undefined;
    if (!cached) {
      throw new Error("Launch or re-create this cloud VM from the host picker to attach.");
    }
    const result = await invoke<RemoteAttachResult>("host_cloud_vm_attach", {
      keyId: cached.keyId,
      vmId: cached.vm.id,
      target: cloudVMTarget(cached.vm),
      hostKey: cached.vm.ssh_host_key || null,
      folder: folder?.trim() || null,
      cols: 100,
      rows: 30,
    });
    return { id: result.id, title: `Cloud: ${cached.vm.label || cached.vm.id}` };
  }

  if (hostId.startsWith("device:")) {
    const deviceId = hostId.slice(7).trim();
    if (!deviceId) throw new Error("Choose a valid paired computer.");
    const cleanFolder = folder?.trim() ?? "";
    if (!cleanFolder) {
      throw new Error("Choose a linked folder before opening a paired terminal.");
    }
    let devices = useRemoteDevicesStore.getState().devices;
    let device = computerDevicesOf(devices).find((item) => item.id === deviceId);
    if (!device) {
      await useRemoteDevicesStore.getState().load();
      devices = useRemoteDevicesStore.getState().devices;
      device = computerDevicesOf(devices).find((item) => item.id === deviceId);
    }
    if (!device || !device.online || !device.remote_control) {
      throw new Error("Paired computer is offline or remote control is disabled.");
    }
    const name = device.name?.trim() || device.id;
    const shell = await openPairedShell(scope, { id: device.id, name }, cleanFolder);
    return { id: encodePairedTarget(shell), title: name };
  }

  throw new Error("Unsupported execution host.");
}

export function connectSshBridgePeer(
  id: string,
  write: (bytes: Uint8Array, reset: boolean) => void,
  interrupt: (error: unknown) => void,
): SshBridgePeer {
  const encoder = new TextEncoder();
  let active = true;
  let unlistenOutput: (() => void) | undefined;
  let unlistenClosed: (() => void) | undefined;

  const release = () => {
    active = false;
    unlistenOutput?.();
    unlistenOutput = undefined;
    unlistenClosed?.();
    unlistenClosed = undefined;
  };

  const attach = async () => {
    if (!isSshBridgeTarget(id)) {
      release();
      throw new Error(
        `Invalid SSH bridge target "${id}"; refusing to fall back to local execution.`,
      );
    }
    try {
      const webview = getCurrentWebview();
      unlistenOutput = await webview.listen<TerminalOutputChunk[]>(
        TERMINAL_OUTPUT_EVENT,
        ({ payload }) => {
          if (!active || !Array.isArray(payload)) return;
          for (const chunk of payload) {
            if (chunk.id !== id) continue;
            write(encoder.encode(chunk.data), Boolean(chunk.reset));
          }
        },
      );
      if (!active) {
        release();
        return;
      }
      unlistenClosed = await webview.listen<{ id?: string }>(
        TERMINAL_CLOSED_EVENT,
        ({ payload }) => {
          if (!active || payload?.id !== id) return;
          release();
          interrupt(new Error(TERMINAL_GONE));
        },
      );
      if (!active) {
        release();
        return;
      }
      const snapshot = await invoke<string>("host_terminal_read", { id, lines: 500 });
      if (!active) {
        release();
        return;
      }
      if (snapshot) {
        write(encoder.encode(snapshot), true);
      }
    } catch (reason) {
      release();
      throw formatSshBridgeError(reason, id);
    }
  };

  return {
    dependsOnLocalBridge: true,
    bridgeTarget: id,
    ready: attach(),
    release,
    async resize(cols: number, rows: number) {
      if (!active) return;
      try {
        await invoke<void>("host_remote_terminal_resize", { id, cols, rows });
      } catch (reason) {
        throw formatSshBridgeError(reason, id);
      }
    },
    async input(data: string) {
      if (!active) return;
      try {
        await invoke<void>("host_remote_terminal_write", { id, data });
      } catch (reason) {
        throw formatSshBridgeError(reason, id);
      }
    },
  };
}

export function closeExecutionHostTerminal(scope: string, target?: string): void {
  if (!target) return;
  if (isSshBridgeTarget(target)) {
    void invoke<void>("host_remote_terminal_close", { id: target }).catch(() => {});
    return;
  }
  const parsed = parsePairedTarget(target);
  if (parsed) {
    const match = computerDevicesOf(useRemoteDevicesStore.getState().devices).find(
      (item) => item.id === parsed.machineId,
    );
    void closePairedShell({
      scope,
      machine: { id: parsed.machineId, name: match?.name?.trim() || parsed.machineId },
      id: parsed.id,
      folder: parsed.folder,
    }).catch(() => {});
  }
}

export function createExecutionPeerConnector(
  scope: string,
  target?: string,
): ExecutionPeerConnector | null {
  if (!target) return null;
  if (isSshBridgeTarget(target)) {
    return {
      connectPeer: (write, interrupt) => connectSshBridgePeer(target, write, interrupt),
      pairedHerdr: false,
      dependsOnLocalBridge: true,
    };
  }
  const parsed = parsePairedTarget(target);
  if (parsed) {
    const match = computerDevicesOf(useRemoteDevicesStore.getState().devices).find(
      (item) => item.id === parsed.machineId,
    );
    const shell: PairedShell = {
      scope,
      machine: { id: parsed.machineId, name: match?.name?.trim() || parsed.machineId },
      id: parsed.id,
      folder: parsed.folder,
    };
    return {
      connectPeer: (write, interrupt) => connectPairedShell(shell, write, interrupt),
      pairedHerdr: isPairedHerdr(parsed.id),
    };
  }
  return null;
}
