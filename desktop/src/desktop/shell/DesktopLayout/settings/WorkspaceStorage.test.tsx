import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { WorkspaceStorage } from "./WorkspaceStorage";
const host = vi.hoisted(() => ({
  invoke: vi.fn(),
  open: vi.fn(),
  folders: {} as Record<string, string>,
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/desktop/shell/DesktopLayout/build-page/workspaces/catalog", () => {
  const catalog = () => ({
    items: [
      { id: "a", name: "Alpha" },
      { id: "b", name: "Beta" },
      { id: "c", name: "Archive", archived: true },
      { id: "x", name: "Scratch" },
    ],
  });
  return {
    useWorkspaceCatalog: catalog,
    useSpaceWorkspaces: catalog,
  };
});
vi.mock("@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_folder", () => ({
  useWorkspaceFolders: () => host.folders,
}));
const view = (scope = "personal") => <WorkspaceStorage scope={scope} onOpen={host.open} />;
const scan = () => fireEvent.click(screen.getByRole("button", { name: "Scan" }));
const result = { bytes: 2048, files: 2, partial: false };
beforeEach(() => {
  vi.resetAllMocks();
  host.folders = { a: "/first", b: "/second", c: "/first", unknown: "/other" };
});
afterEach(cleanup);
it("scans only on request, shares a read for duplicate roots and never displays paths", async () => {
  host.invoke.mockResolvedValueOnce(result).mockRejectedValueOnce(new Error("/second secret"));
  render(view());
  expect(host.invoke).not.toHaveBeenCalled();
  scan();
  await screen.findByText("2 scanned, 1 unavailable");
  expect(host.invoke).toHaveBeenCalledTimes(2);
  expect(host.invoke).toHaveBeenNthCalledWith(1, "project_workspace_storage", {
    modeScope: "personal",
    requestId: expect.any(String),
    folder: "/first",
  });
  expect(screen.getAllByText("2.00 KB")).toHaveLength(2);
  expect(screen.getByText("Unavailable")).toBeTruthy();
  expect(document.body.textContent).not.toMatch(/secret|\/first|\/second|Scratch/);
  fireEvent.click(screen.getByRole("button", { name: "Open workspace Alpha" }));
  expect(host.open).toHaveBeenCalledExactlyOnceWith("a");
});
it("cancels stale requests on navigation or unlink without reading the next folder", async () => {
  let finish!: (value: typeof result) => void;
  host.invoke
    .mockReturnValueOnce(
      new Promise((resolve) => {
        finish = resolve;
      }),
    )
    .mockResolvedValue(undefined);
  const page = render(view());
  scan();
  const { requestId } = host.invoke.mock.calls[0][1];
  page.rerender(view("other"));
  expect(host.invoke).toHaveBeenLastCalledWith("project_cancel_workspace_storage", { requestId });
  await act(async () => finish(result));
  expect(host.invoke).toHaveBeenCalledTimes(2);
  expect(screen.queryByText("Alpha")).toBeNull();
  scan();
  host.folders = {};
  page.rerender(view("other"));
  expect(screen.queryByText("Workspace storage")).toBeNull();
  expect(host.invoke.mock.lastCall?.[0]).toBe("project_cancel_workspace_storage");
});
it("marks partial sizes and keeps the previous run if a rescan is cancelled", async () => {
  host.invoke
    .mockResolvedValueOnce({ ...result, partial: true })
    .mockResolvedValueOnce(result)
    .mockReturnValueOnce(new Promise(() => {}))
    .mockResolvedValue(undefined);
  render(view());
  scan();
  await waitFor(() => expect(screen.getAllByText("Partial scan")).toHaveLength(2));
  fireEvent.click(screen.getByRole("button", { name: "Rescan workspace storage" }));
  fireEvent.click(screen.getByRole("button", { name: "Cancel workspace scan" }));
  expect(screen.getByText("Scan cancelled")).toBeTruthy();
  expect(screen.getAllByText("≥ 2.00 KB")).toHaveLength(2);
});
