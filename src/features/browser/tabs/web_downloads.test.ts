import { beforeEach, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
const listeners = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => void>());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    listeners.set(name, handler);
    return () => listeners.delete(name);
  }),
}));
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));

import {
  clearDownloads,
  downloadsRunning,
  followWebDownloads,
  loadWebDownloads,
  openDownload,
  useWebDownloads,
  type WebDownload,
} from "./web_downloads";

const download = (id: string, state: WebDownload["state"] = "finished"): WebDownload => ({
  id,
  url: `https://example.com/${id}`,
  path: `/Downloads/${id}`,
  fileName: id,
  spaceId: "",
  state,
  startedAt: 1,
  exists: true,
});

beforeEach(() => {
  invoke.mockReset();
  useWebDownloads.setState({ items: [], loaded: false, failed: false });
});

it("lists this computer's downloads", async () => {
  invoke.mockResolvedValue([download("a.pdf")]);
  await loadWebDownloads();
  expect(invoke).toHaveBeenCalledWith("browser_downloads_list");
  expect(useWebDownloads.getState()).toMatchObject({
    items: [download("a.pdf")],
    loaded: true,
    failed: false,
  });
});

it("says the list failed and keeps what it had", async () => {
  useWebDownloads.setState({ items: [download("old")] });
  invoke.mockRejectedValue(new Error("no"));
  await loadWebDownloads();
  expect(useWebDownloads.getState()).toMatchObject({
    items: [download("old")],
    loaded: true,
    failed: true,
  });
});

it("opens a download and clears the list", async () => {
  invoke.mockResolvedValue([]);
  await openDownload("a");
  expect(invoke).toHaveBeenCalledWith("browser_download_open", { request: { id: "a" } });
  useWebDownloads.setState({ items: [download("a")] });
  await clearDownloads();
  expect(invoke).toHaveBeenCalledWith("browser_downloads_clear");
  expect(useWebDownloads.getState().items).toEqual([]);
});

it("still reloads the list when clearing fails", async () => {
  invoke.mockImplementation(async (command: string) => {
    if (command === "browser_downloads_clear") throw new Error("no");
    return [download("kept")];
  });
  await clearDownloads();
  expect(useWebDownloads.getState().items).toEqual([download("kept")]);
});

it("counts the downloads still running", () => {
  expect(
    downloadsRunning([download("a", "in_progress"), download("b"), download("c", "in_progress")]),
  ).toBe(2);
});

it("reloads when the person downloads something, not when an agent does", async () => {
  invoke.mockResolvedValue([]);
  followWebDownloads();
  followWebDownloads();
  await vi.waitFor(() => expect(listeners.has("misty://browser-download")).toBe(true));
  const listed = () =>
    invoke.mock.calls.filter(([command]) => command === "browser_downloads_list");
  expect(listed()).toHaveLength(1);
  listeners.get("misty://browser-download")!({ payload: { initiator: "agent" } });
  expect(listed()).toHaveLength(1);
  listeners.get("misty://browser-download")!({ payload: { initiator: "human" } });
  expect(listed()).toHaveLength(2);
});
