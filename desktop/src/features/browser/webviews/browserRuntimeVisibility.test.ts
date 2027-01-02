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
  markBrowserPerf: vi.fn(),
  returnKeyboardToPage: vi.fn(),
  hideRequest: (id: string) => ({ id }),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@app/windows", () => windows);

import { presentReconciledPage } from "./browserRuntimeVisibility";

beforeEach(() => {
  windows.desiredVisibleRuntimeIds.clear();
  windows.visibleRuntimeIds.clear();
  windows.setBrowserPagePresented.mockReset();
  windows.completeHandoff.mockReset();
  invoke.mockReset().mockResolvedValue(true);
});

it("hides a page that is no longer wanted once placed", async () => {
  windows.visibleRuntimeIds.add("page-1");
  await presentReconciledPage("page-1");
  expect(windows.visibleRuntimeIds.has("page-1")).toBe(false);
  expect(invoke).toHaveBeenCalledWith("browser_webview_hide", {
    request: { id: "page-1" },
  });
});

it("shows a wanted page and finishes the switch to it", async () => {
  windows.desiredVisibleRuntimeIds.add("page-1");
  await presentReconciledPage("page-1");
  expect(invoke).not.toHaveBeenCalled();
  expect(windows.setBrowserPagePresented).toHaveBeenLastCalledWith("page-1", true);
  expect(windows.completeHandoff).toHaveBeenCalledWith("page-1");
});
