import { beforeEach, expect, it, vi } from "vitest";

vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("./use_agents_store", () => ({
  agentsDeviceSnapshot: vi.fn(async () => ({
    device: { id: "local", status: "online" },
    scopes: [
      { id: "scope_docs", displayName: "Docs", kind: "local_folder", available: true },
      { id: "scope_blog", displayName: "blog", kind: "local_folder", available: true },
    ],
  })),
}));
vi.mock("./use_agent_device_store", () => ({
  ensureAgentDevice: vi.fn(async () => ({ id: "device_1" })),
}));

import { desktopDeviceGrants } from "./device_grants";

beforeEach(() => vi.clearAllMocks());

it("grants this computer's workspace and none of the shared folders", async () => {
  const contexts = await desktopDeviceGrants();
  expect(contexts.map((context) => `${context.kind}:${context.opaqueRef}`)).toEqual([
    "workspace:workspace:device_1",
  ]);
  expect(contexts[0]!.capabilities).toContain("shell.run");
});
