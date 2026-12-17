import { act, cleanup, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { afterEach, expect, it, vi } from "vitest";
import { readHostResources } from "@/native/host_resources";
import {
  activityItems,
  defaultActivity,
  moveActivitySection,
  showActivitySection,
} from "./activity_details";
import { ActivityLoad } from "./ActivityLoad";

const host = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke: host }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
const base = { cpuPercent: 24, cpuCount: 8, memoryUsed: 6e9, memoryTotal: 8e9 };
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  vi.useRealTimers();
  host.mockReset();
});

it("keeps T3's order across new sections, strips unknown ids and only stores explicit changes", () => {
  const updated = activityItems({
    order: ["session", "session", "bad", "environment"],
    visibility: { session: false, machineLoad: "true" },
  });
  expect(updated.map((s) => s.id)).toEqual([
    "session",
    "connectors",
    "context",
    "tasks",
    "outputs",
    "changes",
    "turns",
    "machineLoad",
    "environment",
  ]);
  expect(updated.filter((s) => !s.visible).map((s) => s.id)).toEqual(["session", "machineLoad"]);
  const moved = moveActivitySection(defaultActivity, "session", "environment");
  expect(moved.order.slice(0, 2)).toEqual(["session", "environment"]);
  expect(moveActivitySection(moved, "environment", "session")).toEqual(defaultActivity);
  const shown = showActivitySection(defaultActivity, "machineLoad", true);
  expect(shown.visibility).toEqual({ machineLoad: true });
  expect(showActivitySection(shown, "machineLoad", false)).toEqual(defaultActivity);
});

it("accepts older workers, bounds free disk space and rejects invalid counters", async () => {
  host
    .mockResolvedValueOnce(base)
    .mockResolvedValueOnce({ ...base, disk: { freeBytes: 21, totalBytes: 20, path: "secret" } })
    .mockResolvedValueOnce({ ...base, memoryUsed: 9e9 });
  expect(await readHostResources()).toEqual(base);
  expect(host.mock.calls[0]).toEqual(["project_host_resources"]);
  expect(await readHostResources(true)).toEqual({
    ...base,
    disk: { freeBytes: 20, totalBytes: 20 },
  });
  await expect(readHostResources()).rejects.toThrow("Invalid host sample");
});

it("only samples the visible local section, drops late results and clears stale readings on failure", async () => {
  vi.useFakeTimers();
  let intersect!: (changes: { isIntersecting: boolean }[]) => void;
  const disconnect = vi.fn();
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      constructor(callback: typeof intersect) {
        intersect = callback;
      }
      observe() {}
      disconnect = disconnect;
    },
  );
  const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
  let resolve!: (value: typeof base) => void;
  host
    .mockReturnValueOnce(
      new Promise<typeof base>((done) => {
        resolve = done;
      }),
    )
    .mockResolvedValueOnce({ ...base, disk: { freeBytes: 4, totalBytes: 10 } })
    .mockRejectedValueOnce(new Error("offline"));
  const view = render(
    <TooltipProvider>
      <ActivityLoad />
    </TooltipProvider>,
  );
  expect(host).not.toHaveBeenCalled();
  await act(async () => {
    intersect([{ isIntersecting: true }]);
  });
  expect(host).toHaveBeenCalledWith("project_host_resources", { includeDisk: true });
  await act(async () => {
    visibility.mockReturnValue("hidden");
    document.dispatchEvent(new Event("visibilitychange"));
    resolve(base);
    await vi.advanceTimersByTimeAsync(10000);
  });
  expect(screen.queryAllByRole("meter")).toHaveLength(0);
  expect(host).toHaveBeenCalledTimes(1);
  await act(async () => {
    visibility.mockReturnValue("visible");
    document.dispatchEvent(new Event("visibilitychange"));
  });
  expect(screen.getByText("This computer")).toBeTruthy();
  expect(screen.getAllByRole("meter").map((m) => m.getAttribute("aria-valuenow"))).toEqual([
    "24",
    "75",
    "60",
  ]);
  await act(async () => {
    await vi.advanceTimersByTimeAsync(5000);
  });
  expect(screen.queryAllByRole("meter")).toHaveLength(0);
  expect(screen.getByRole("status").textContent).toContain("unavailable");
  await act(async () => {
    intersect([{ isIntersecting: false }]);
    await vi.advanceTimersByTimeAsync(10000);
  });
  expect(host).toHaveBeenCalledTimes(3);
  view.unmount();
  expect(disconnect).toHaveBeenCalled();
});
