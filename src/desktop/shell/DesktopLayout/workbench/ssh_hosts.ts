import { invoke } from "@/native/invoke";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

export interface SshRemote {
  name: string;
  target: string;
  forward_agent: boolean;
  session?: string | null;
}

export interface RemoteMachineStatus {
  name: string;
  target: string;
  local: boolean;
  online: boolean;
  session: string;
  forward_agent: boolean;
  host_version?: string | null;
  terminals: number;
  running: number;
  waiting: number;
  error?: string | null;
  bootstrap_command: string;
}

export interface ForwardedPortRule {
  id: string;
  hostId: string;
  target: string;
  localPort: number;
  remotePort: number;
  label?: string;
}

export interface ActivePortForward {
  id: string;
  target: string;
  localPort: number;
  remotePort: number;
  pid?: number | null;
}

const emptyPorts: ForwardedPortRule[] = [];

/**
 * Validates an SSH destination (such as `dev@buildbox` or `buildbox.internal`).
 * Rejects control characters, whitespace, and leading dashes to prevent SSH
 * flag injection (e.g. `-oProxyCommand=...`).
 */
export function validateSshTarget(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 253) return null;
  if (trimmed.startsWith("-")) return null;
  if (/[\s\p{Cc}]/u.test(trimmed)) return null;
  if (!/^(?:[A-Za-z0-9._-]+@)?[A-Za-z0-9._:-]+$/.test(trimmed)) return null;
  return trimmed;
}

export function validatePort(port: number): boolean {
  return Number.isInteger(port) && port >= 1024 && port <= 65535;
}

export function formatPortForwardCommand(
  target: string,
  localPort: number,
  remotePort: number,
): string {
  const clean = validateSshTarget(target);
  if (!clean) throw new Error("Invalid SSH target.");
  if (!validatePort(localPort) || !validatePort(remotePort)) {
    throw new Error("Ports must be integers between 1024 and 65535.");
  }
  return `ssh -N -L ${localPort}:127.0.0.1:${remotePort} ${clean}`;
}

export function listSshRemotes(): Promise<SshRemote[]> {
  return invoke<SshRemote[]>("host_remotes_list");
}

export function saveSshRemote(input: {
  name: string;
  target: string;
  forwardAgent?: boolean;
  session?: string;
}): Promise<SshRemote[]> {
  const cleanName = input.name.trim();
  const cleanTarget = validateSshTarget(input.target);
  if (!cleanName) throw new Error("Enter a name for this SSH host.");
  if (!cleanTarget) throw new Error("Enter a valid SSH target such as dev@buildbox.");
  return invoke<SshRemote[]>("host_remotes_save", {
    name: cleanName,
    target: cleanTarget,
    forwardAgent: Boolean(input.forwardAgent),
    session: input.session?.trim() || null,
  });
}

export function removeSshRemote(name: string): Promise<boolean> {
  return invoke<boolean>("host_remotes_remove", { name });
}

export function readHostRemotesStatus(): Promise<RemoteMachineStatus[]> {
  return invoke<RemoteMachineStatus[]>("host_remotes_status");
}

export function listActivePortForwards(): Promise<ActivePortForward[]> {
  return invoke<ActivePortForward[]>("host_remote_forward_list");
}

export function startPortForward(
  rule: Pick<ForwardedPortRule, "id" | "target" | "localPort" | "remotePort">,
): Promise<ActivePortForward> {
  const cleanTarget = validateSshTarget(rule.target);
  if (!cleanTarget) throw new Error("Invalid SSH target.");
  if (!validatePort(rule.localPort) || !validatePort(rule.remotePort)) {
    throw new Error("Ports must be integers between 1024 and 65535.");
  }
  return invoke<ActivePortForward>("host_remote_forward_start", {
    id: rule.id,
    target: cleanTarget,
    localPort: rule.localPort,
    remotePort: rule.remotePort,
  });
}

export function stopPortForward(id: string): Promise<boolean> {
  return invoke<boolean>("host_remote_forward_stop", { id });
}

export function executionHostLabel(
  hostId: string | undefined,
  remotes: readonly Pick<RemoteMachineStatus, "name" | "target">[],
  computers: readonly { id: string; name?: string | null }[],
): string {
  if (!hostId || hostId === "local") return "This machine";
  if (hostId.startsWith("ssh:")) {
    const name = hostId.slice(4);
    const match = remotes.find((r) => r.name === name);
    return match ? match.name : name || "SSH remote";
  }
  if (hostId.startsWith("device:")) {
    const id = hostId.slice(7);
    const match = computers.find((c) => c.id === id);
    return match?.name?.trim() || "Paired computer";
  }
  if (hostId.startsWith("cloud:")) {
    return "Cloud VM";
  }
  return hostId;
}

function normalizeForwardedPorts(raw: unknown): ForwardedPortRule[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  const out: ForwardedPortRule[] = [];
  const seen = new Set<string>();
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const rule = item as Partial<ForwardedPortRule>;
    const target = typeof rule.target === "string" ? validateSshTarget(rule.target) : null;
    if (
      typeof rule.id !== "string" ||
      !rule.id.trim() ||
      seen.has(rule.id) ||
      typeof rule.hostId !== "string" ||
      !rule.hostId.trim() ||
      !target ||
      typeof rule.localPort !== "number" ||
      !validatePort(rule.localPort) ||
      typeof rule.remotePort !== "number" ||
      !validatePort(rule.remotePort)
    ) {
      continue;
    }
    seen.add(rule.id);
    out.push({
      id: rule.id.trim(),
      hostId: rule.hostId.trim(),
      target,
      localPort: rule.localPort,
      remotePort: rule.remotePort,
      ...(typeof rule.label === "string" && rule.label.trim()
        ? { label: rule.label.trim().slice(0, 64) }
        : {}),
    });
  }
  return out;
}

const portStorage = createDeviceSettingMap<ForwardedPortRule[]>({
  scope: "shell.forwarded-ports.v1",
  normalize: normalizeForwardedPorts,
});

export function useForwardedPorts(scope: string | undefined): ForwardedPortRule[] {
  return portStorage.useEntry(scope) ?? emptyPorts;
}

export function addForwardedPort(
  scope: string,
  input: Omit<ForwardedPortRule, "id">,
): ForwardedPortRule {
  const cleanTarget = validateSshTarget(input.target);
  if (!cleanTarget) throw new Error("Invalid SSH target.");
  if (!validatePort(input.localPort) || !validatePort(input.remotePort)) {
    throw new Error("Ports must be integers between 1024 and 65535.");
  }
  const entry: ForwardedPortRule = {
    id: `fwd-${crypto.randomUUID()}`,
    hostId: input.hostId.trim(),
    target: cleanTarget,
    localPort: input.localPort,
    remotePort: input.remotePort,
    ...(input.label?.trim() ? { label: input.label.trim().slice(0, 64) } : {}),
  };
  portStorage.set(scope, (prev = emptyPorts) => [...prev, entry]);
  return entry;
}

export function removeForwardedPort(scope: string, id: string) {
  portStorage.set(scope, (prev = emptyPorts) => prev.filter((item) => item.id !== id));
}
