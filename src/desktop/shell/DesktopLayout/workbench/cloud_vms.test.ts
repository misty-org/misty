import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  clearCachedCloudVMs,
  cloudVMHostId,
  cloudVMTarget,
  createCloudVM,
  deleteCloudVM,
  getCachedCloudVM,
  listCloudVMs,
} from "./cloud_vms";

const mocks = vi.hoisted(() => ({
  apiRequest: vi.fn(),
  invoke: vi.fn(),
}));

vi.mock("@/api/client", () => ({ apiRequest: mocks.apiRequest }));
vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));

const originalFetch = globalThis.fetch;

beforeEach(() => {
  vi.clearAllMocks();
  clearCachedCloudVMs();
  mocks.apiRequest.mockResolvedValue({ proof: "proof-1" });
});

afterEach(() => {
  globalThis.fetch = originalFetch;
});

describe("cloud_vms client", () => {
  it("maps 503 vms_not_configured to configured=false", async () => {
    globalThis.fetch = vi.fn(
      async () =>
        new Response(JSON.stringify({ code: "vms_not_configured" }), {
          status: 503,
          headers: { "Content-Type": "application/json" },
        }),
    ) as unknown as typeof fetch;

    const result = await listCloudVMs();
    expect(result).toEqual({ vms: [], configured: false });
  });

  it("creates an ephemeral Ed25519 key, launches a VM, caches it, and discards key on delete", async () => {
    mocks.invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "host_cloud_vm_key_create") {
        return { key_id: "vmk_1", public_key: "ssh-ed25519 AAAA", fingerprint: "SHA256:abc" };
      }
      return true;
    });
    const vm = {
      id: "vm_0123456789abcdef01234567",
      account_id: "acct-1",
      worktree_id: "repo/main",
      label: "Sandbox",
      driver: "fly",
      region: "sjc",
      image: "img:latest",
      ssh_host: "vm.internal",
      ssh_port: 22,
      ssh_user: "misty",
      ssh_public_key_fp: "SHA256:abc",
      status: "running",
      ttl_seconds: 14400,
      idle_timeout_seconds: 1800,
      created_at: "2026-12-17T00:00:00Z",
      last_heartbeat_at: "2026-12-17T00:00:00Z",
      expires_at: "2026-12-17T04:00:00Z",
    };
    globalThis.fetch = vi.fn(async (_url, init) => {
      if (init?.method === "POST") {
        return new Response(JSON.stringify({ vm }), { status: 201 });
      }
      return new Response(null, { status: 204 });
    }) as unknown as typeof fetch;

    const created = await createCloudVM({
      worktreeId: "repo/main",
      label: "Sandbox",
      region: "sjc",
    });
    expect(created.id).toBe(vm.id);
    expect(cloudVMHostId(created.id)).toBe(`cloud:${vm.id}`);
    expect(cloudVMTarget(created)).toBe("ssh://misty@vm.internal:22");
    expect(getCachedCloudVM(vm.id)?.keyId).toBe("vmk_1");

    await deleteCloudVM(vm.id);
    expect(getCachedCloudVM(vm.id)).toBeUndefined();
    expect(mocks.invoke).toHaveBeenCalledWith("host_cloud_vm_key_discard", { keyId: "vmk_1" });
  });

  it("discards the ephemeral key if VM creation fails", async () => {
    mocks.invoke.mockResolvedValue({
      key_id: "vmk_fail",
      public_key: "ssh-ed25519 AAAA",
      fingerprint: "SHA256:abc",
    });
    globalThis.fetch = vi.fn(
      async () => new Response(JSON.stringify({ code: "vm_quota_exceeded" }), { status: 429 }),
    ) as unknown as typeof fetch;

    await expect(createCloudVM({ worktreeId: "repo/main" })).rejects.toThrow(/limit reached/);
    expect(mocks.invoke).toHaveBeenCalledWith("host_cloud_vm_key_discard", { keyId: "vmk_fail" });
  });
});
