import { beforeEach, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
const windows = vi.hoisted(() => ({
  desiredVisibleRuntimeIds: new Set<string>(),
  visibleRuntimeIds: new Set<string>(),
  enqueue: vi.fn((_id: string, task: () => Promise<void>) => task()),
  setBrowserPagePresented: vi.fn(),
  cancelDeferredHide: vi.fn(),
  completeHandoff: vi.fn(),
  deferHideUntilHandoff: vi.fn(),
  hasPendingHandoff: vi.fn(() => false),
  markBrowserPerf: vi.fn(),
  hideRequest: (id: string) => ({ id, keepLive: true }),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@/features/app-windows", () => windows);

import { presentReconciledPage } from "./browser_runtime_visibility";

beforeEach(() => {
  windows.desiredVisibleRuntimeIds.clear();
  windows.visibleRuntimeIds.clear();
  windows.setBrowserPagePresented.mockReset();
  windows.completeHandoff.mockReset();
  windows.hasPendingHandoff.mockReset().mockReturnValue(false);
  invoke.mockReset().mockResolvedValue(true);
});

it("hides a page that is no longer wanted once placed", async () => {
  windows.visibleRuntimeIds.add("page-1");
  await presentReconciledPage("page-1", false);
  expect(windows.visibleRuntimeIds.has("page-1")).toBe(false);
  expect(invoke).toHaveBeenCalledWith("browser_webview_hide", {
    request: { id: "page-1", keepLive: true },
  });
});

it("shows an existing page at once and asks a new one whether it has painted", async () => {
  windows.desiredVisibleRuntimeIds.add("page-1");
  await presentReconciledPage("page-1", false);
  expect(invoke).not.toHaveBeenCalled();
  expect(windows.setBrowserPagePresented).toHaveBeenLastCalledWith("page-1", true);

  await presentReconciledPage("page-1", true);
  expect(windows.setBrowserPagePresented).toHaveBeenLastCalledWith("page-1", false);
  invoke.mockResolvedValue(false);
  await presentReconciledPage("page-1", false);
  expect(invoke).toHaveBeenCalledTimes(2);
  expect(windows.setBrowserPagePresented).toHaveBeenLastCalledWith("page-1", true);
});

it("asks while another page is handing off, and treats a failed ask as painted", async () => {
  windows.desiredVisibleRuntimeIds.add("page-2");
  windows.hasPendingHandoff.mockReturnValue(true);
  invoke.mockRejectedValue(new Error("no"));
  await presentReconciledPage("page-2", false);
  expect(invoke).toHaveBeenCalledWith("browser_webview_held", { request: { id: "page-2" } });
  expect(windows.completeHandoff).toHaveBeenCalledWith("page-2");
});
