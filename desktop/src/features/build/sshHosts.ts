import { invoke } from "@api/native/invoke";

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
