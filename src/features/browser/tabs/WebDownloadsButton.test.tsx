import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));

import { WebDownloadsButton } from "./WebDownloadsButton";
import { useWebDownloads, type WebDownload } from "./web_downloads";

const download = (id: string, extra: Partial<WebDownload> = {}): WebDownload => ({
  id,
  url: `https://example.com/${id}`,
  path: `/Downloads/${id}`,
  fileName: id,
  spaceId: "",
  state: "finished",
  startedAt: Date.now() - 1000,
  finishedAt: Date.now(),
  exists: true,
  ...extra,
});

let listed: WebDownload[] | Error;

beforeEach(() => {
  listed = [];
  useWebDownloads.setState({ items: [], loaded: false, failed: false });
  invoke.mockReset().mockImplementation(async (command: string) => {
    if (command === "browser_downloads_list") {
      if (listed instanceof Error) throw listed;
      return listed;
    }
    return undefined;
  });
});

afterEach(cleanup);

function button() {
  const props = { spaceName: (id: string) => `Space ${id}`, onShowFiles: vi.fn() };
  render(<WebDownloadsButton {...props} />);
  return props;
}

const open = async (name = "Downloads") => {
  fireEvent.click(await screen.findByRole("button", { name }));
};

it("lists downloads, says where each went, and opens a finished one", async () => {
  listed = [
    download("report.pdf", { spaceId: "s1" }),
    download("gone.zip", { exists: false }),
    download("broken.bin", { state: "failed", error: "Disk full" }),
    download("cut.iso", { state: "interrupted" }),
    download("here.txt"),
  ];
  const props = button();
  await waitFor(() => expect(useWebDownloads.getState().loaded).toBe(true));
  await open();
  expect(screen.getByText("Space s1 › Downloads")).toBeTruthy();
  expect(screen.getByText("Moved or deleted")).toBeTruthy();
  expect(screen.getByText("Disk full")).toBeTruthy();
  expect(screen.getByText("Stopped when Misty quit")).toBeTruthy();
  expect(screen.getByText("Downloads on this computer")).toBeTruthy();
  fireEvent.click(screen.getByText("here.txt"));
  expect(invoke).toHaveBeenCalledWith("browser_download_open", { request: { id: "here.txt" } });
  fireEvent.click(screen.getByRole("button", { name: "Show in Files" }));
  expect(props.onShowFiles).toHaveBeenCalledWith("s1");
});

it("counts the downloads in progress on its button", async () => {
  useWebDownloads.setState({
    items: [download("a", { state: "in_progress" }), download("b", { state: "in_progress" })],
    loaded: true,
  });
  button();
  expect(await screen.findByRole("button", { name: "Downloads, 2 in progress" })).toBeTruthy();
});

it("clears the list", async () => {
  useWebDownloads.setState({ items: [download("a")], loaded: true });
  button();
  await open();
  listed = [];
  fireEvent.click(screen.getByRole("button", { name: "Clear list" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("browser_downloads_clear"));
  expect(await screen.findByText("No downloads yet")).toBeTruthy();
});

it("says the list couldn't load and tries again", async () => {
  act(() => useWebDownloads.setState({ loaded: true, failed: true }));
  button();
  await open();
  listed = [download("back.pdf")];
  fireEvent.click(await screen.findByRole("button", { name: "Try again" }));
  expect(await screen.findByText("back.pdf")).toBeTruthy();
});

it("pauses, resumes and stops a download in progress", async () => {
  listed = [
    download("big.iso", { state: "in_progress", received: 50, total: 100 }),
    download("half.zip", { state: "paused", received: 10, total: 100 }),
  ];
  useWebDownloads.setState({ items: listed, loaded: true });
  button();
  fireEvent.click(await screen.findByRole("button", { name: /^Downloads/ }));
  expect(screen.getByRole("progressbar", { name: "Downloading big.iso" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Pause download" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("browser_download_pause", {
      request: { id: "big.iso" },
    }),
  );
  fireEvent.click(screen.getByRole("button", { name: "Resume" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("browser_download_resume", {
      request: { id: "half.zip" },
    }),
  );
  fireEvent.click(screen.getAllByRole("button", { name: "Stop download" })[0]!);
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("browser_download_stop", {
      request: { id: "big.iso" },
    }),
  );
});
