import { beforeEach, expect, it, vi } from "vitest";
const mocks = vi.hoisted(() => ({
  invoke: vi.fn(async (_command: string, _args?: unknown) => undefined),
  save: vi.fn(async (value: boolean) => ({ settings: { keep_awake_for_agents: value } })),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: { updateKeepAwake: mocks.save },
}));
import { changeAwakeMode } from "./keep_awake";

beforeEach(() => vi.clearAllMocks());

it("saves the setting before the native side looks again", async () => {
  await changeAwakeMode("off");
  expect(mocks.save).toHaveBeenCalledWith(false);
  expect(mocks.invoke.mock.calls).toEqual([
    ["power_keep_awake", {}],
    ["power_keep_awake", { manual: "stop" }],
  ]);
  expect(mocks.save.mock.invocationCallOrder[0]!).toBeLessThan(
    mocks.invoke.mock.invocationCallOrder[0]!,
  );
});

it("leaves the setting alone for a timed hold", async () => {
  await changeAwakeMode("hour");
  expect(mocks.save).not.toHaveBeenCalled();
  expect(mocks.invoke).toHaveBeenCalledWith("power_keep_awake", { manual: "hour" });
});
