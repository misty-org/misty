import { cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

const here = vi.hoisted(() => vi.fn());
const there = vi.hoisted(() => vi.fn());
vi.mock("@features/agents/engine-config/usage", async (original) => ({
  ...(await original<object>()),
  usageLimits: here,
}));
vi.mock("@misty/agent-kit/host/appRequests", () => ({ askApp: there }));

const { useEngineLimits } = await import("./engineLimits");

const answer = (usedPercent: number) => ({
  providers: [
    {
      id: "claude",
      status: "ok",
      windows: [{ id: "w", kind: "session", label: "Session", usedPercent }],
    },
  ],
});
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

it("reads this computer's own limits for an agent that runs here", async () => {
  here.mockResolvedValue(answer(12));
  const { result } = renderHook(() => useEngineLimits("claude"));
  await waitFor(() => expect(result.current.plans[0]?.usedPercent).toBe(12));
  expect(there).not.toHaveBeenCalled();
});

it("asks the computer the agent runs on, and never shows this one's limits for it", async () => {
  there.mockResolvedValue(answer(70));
  const { result } = renderHook(() => useEngineLimits("claude", "device:tower"));
  await waitFor(() => expect(result.current.plans[0]?.usedPercent).toBe(70));
  expect(there).toHaveBeenCalledWith("tower", "usage.limits", { refresh: false });
  expect(here).not.toHaveBeenCalled();
});

it("asks nobody for an SSH server or an agent that reports no limits", () => {
  expect(renderHook(() => useEngineLimits("claude", "ssh:box")).result.current.supported).toBe(
    false,
  );
  expect(renderHook(() => useEngineLimits("opencode")).result.current.supported).toBe(false);
  expect(here).not.toHaveBeenCalled();
  expect(there).not.toHaveBeenCalled();
});
