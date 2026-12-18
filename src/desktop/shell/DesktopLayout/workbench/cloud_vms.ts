import { fetchCloudVM } from "@/api/cloud_vms";
import { invoke } from "@/native/invoke";

export interface CloudVM {
  id: string;
  account_id: string;
  worktree_id: string;
  label: string;
  driver: string;
  region: string;
  image: string;
  ssh_host: string;
  ssh_port: number;
  ssh_user: string;
  ssh_public_key_fp: string;
  ssh_host_key?: string;
  status: "starting" | "running" | "stopping" | "stopped" | "failed";
  ttl_seconds: number;
  idle_timeout_seconds: number;
  created_at: string;
  last_heartbeat_at: string;
  expires_at: string;
  stopped_at?: string;
}

export interface EphemeralKeyInfo {
  key_id: string;
  public_key: string;
  fingerprint: string;
}

export interface CachedCloudVM {
  vm: CloudVM;
  keyId: string;
}

export class CloudVMConfigError extends Error {
  readonly code = "vms_not_configured";
  constructor(message = "Cloud VMs are not configured on this server.") {
    super(message);
    this.name = "CloudVMConfigError";
  }
}

const sessionCache = new Map<string, CachedCloudVM>();

export function resolveCloudVMBaseUrl(): string {
  const configured =
    typeof import.meta.env.VITE_MISTY_CLOUD_URL === "string"
      ? import.meta.env.VITE_MISTY_CLOUD_URL.trim()
      : "";
  if (configured) return configured.replace(/\/+$/, "");
  return import.meta.env.DEV ? "http://127.0.0.1:8091" : "https://billing.mistysys.com";
}

export function cloudVMHostId(vmId: string): string {
  return `cloud:${vmId}`;
}

export function cloudVMTarget(vm: Pick<CloudVM, "ssh_user" | "ssh_host" | "ssh_port">): string {
  const user = vm.ssh_user.trim() || "misty";
  const host = vm.ssh_host.trim();
  const port = vm.ssh_port || 22;
  if (!host) throw new Error("Cloud VM has no SSH host address yet.");
  return `ssh://${user}@${host}:${port}`;
}

export function getCachedCloudVM(vmId: string): CachedCloudVM | undefined {
  return sessionCache.get(vmId);
}

export function clearCachedCloudVMs(): void {
  sessionCache.clear();
}

export async function fetchAccountProof(): Promise<string> {
  const { apiRequest } = await import("@/api/client");
  const result = await apiRequest<{ proof: string }>("/me/account-proof", { method: "POST" });
  if (!result?.proof) {
    throw new Error("Sign in to Misty before launching a cloud VM.");
  }
  return result.proof;
}

async function cloudFetch<T>(path: string, init: RequestInit = {}): Promise<T> {
  const proof = await fetchAccountProof();
  const headers = new Headers(init.headers);
  headers.set("Authorization", `Bearer ${proof}`);
  if (init.body && !headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json");
  }
  const response = await fetchCloudVM(`${resolveCloudVMBaseUrl()}${path}`, {
    ...init,
    headers,
  });
  if (response.status === 204) return undefined as T;
  const text = await response.text();
  let parsed: { code?: string; error?: string } | null = null;
  try {
    parsed = text ? (JSON.parse(text) as { code?: string; error?: string }) : null;
  } catch {
    parsed = null;
  }
  if (!response.ok) {
    if (response.status === 503 && parsed?.code === "vms_not_configured") {
      throw new CloudVMConfigError();
    }
    if (response.status === 429 && parsed?.code === "vm_quota_exceeded") {
      throw new Error("Cloud VM limit reached. Stop an existing VM before launching another.");
    }
    throw new Error(
      parsed?.error || parsed?.code || `Cloud VM request failed (${response.status}).`,
    );
  }
  return (parsed ?? {}) as T;
}

export async function listCloudVMs(): Promise<{ vms: CloudVM[]; configured: boolean }> {
  try {
    const result = await cloudFetch<{ vms?: CloudVM[] }>("/v1/vms");
    return { vms: Array.isArray(result.vms) ? result.vms : [], configured: true };
  } catch (error) {
    if (error instanceof CloudVMConfigError) {
      return { vms: [], configured: false };
    }
    throw error;
  }
}

export async function createCloudVM(input: {
  worktreeId: string;
  label?: string;
  region?: string;
}): Promise<CloudVM> {
  const worktreeId = input.worktreeId.trim() || "default";
  const key = await invoke<EphemeralKeyInfo>("host_cloud_vm_key_create", { worktreeId });
  try {
    const result = await cloudFetch<{ vm: CloudVM }>("/v1/vms", {
      method: "POST",
      body: JSON.stringify({
        worktree_id: worktreeId,
        label: input.label?.trim() || "",
        region: input.region?.trim().toLowerCase() || "",
        ssh_public_key: key.public_key,
      }),
    });
    sessionCache.set(result.vm.id, { vm: result.vm, keyId: key.key_id });
    return result.vm;
  } catch (error) {
    void invoke("host_cloud_vm_key_discard", { keyId: key.key_id }).catch(() => {});
    throw error;
  }
}

export async function heartbeatCloudVM(vmId: string): Promise<CloudVM> {
  const result = await cloudFetch<{ vm: CloudVM }>(
    `/v1/vms/${encodeURIComponent(vmId)}/heartbeat`,
    {
      method: "POST",
    },
  );
  const cached = sessionCache.get(vmId);
  if (cached) {
    sessionCache.set(vmId, { ...cached, vm: result.vm });
  }
  return result.vm;
}

export async function deleteCloudVM(vmId: string): Promise<void> {
  await cloudFetch<void>(`/v1/vms/${encodeURIComponent(vmId)}`, { method: "DELETE" });
  const cached = sessionCache.get(vmId);
  sessionCache.delete(vmId);
  if (cached) {
    void invoke("host_cloud_vm_key_discard", { keyId: cached.keyId }).catch(() => {});
  }
}
