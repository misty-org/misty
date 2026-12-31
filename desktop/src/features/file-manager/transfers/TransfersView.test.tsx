import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { TooltipProvider } from "@misty-ui/desktop";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { answer, flush, resetNative, sent } from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/nativeInvoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));
vi.mock(
  "@tauri-apps/api/webview",
  async () => (await import("@/features/file-manager/tests/native")).webview,
);
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => path,
}));

import { PaneContext, type PaneAPI } from "@/features/file-manager/paneContext";
import { useTransfers, type Transfer } from "./transfers";
import { TransfersView } from "./TransfersView";

const transfer = (opId: string, more: Partial<Transfer> = {}): Transfer => ({
  opId,
  label: "Copying",
  queuedAt: Date.UTC(2026, 1, 1),
  state: "running",
  doneBytes: 50,
  totalBytes: 200,
  from: "/a/photos",
  to: "/b",
  ...more,
});

function seed(list: Transfer[]) {
  useTransfers.setState({
    byId: Object.fromEntries(list.map((each) => [each.opId, each])),
    order: list.map((each) => each.opId),
    paused: false,
  });
}

const view = (onClose = vi.fn()) =>
  render(
    <TooltipProvider>
      <TransfersView onClose={onClose} />
    </TooltipProvider>,
  );

beforeEach(() => {
  resetNative();
  answer("jobs_list", []);
});
afterEach(cleanup);

describe("TransfersView", () => {
  it("says when there are no transfers yet", () => {
    seed([]);
    const onClose = vi.fn();
    view(onClose);
    expect(screen.getByText("No transfers yet")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalled();
  });

  it("lists transfers with their progress, state and errors", () => {
    seed([
      transfer("run", { item: "a.jpg" }),
      transfer("wait", { state: "queued", label: "Moving" }),
      transfer("ok", { state: "done", label: "Zipping", totalBytes: 0 }),
      transfer("bad", { state: "failed", error: "disk full" }),
      transfer("stop", { state: "cancelled", to: undefined }),
      transfer("hold", { state: "paused", jobId: "hold", totalBytes: 0 }),
    ]);
    view();
    expect(screen.getByText("Copying a.jpg")).toBeTruthy();
    expect(screen.getByText("25%")).toBeTruthy();
    expect(screen.getByText("0%")).toBeTruthy();
    expect(screen.getByText("Copying: disk full")).toBeTruthy();
    expect(screen.getAllByText("photos").length).toBeGreaterThan(0);
    expect(screen.getAllByText("200 B").length).toBeGreaterThan(0);
  });

  it("narrows by search and says when nothing matches", () => {
    seed([transfer("one", { label: "Copying" }), transfer("two", { label: "Moving" })]);
    view();
    fireEvent.change(screen.getByRole("searchbox", { name: "Search transfers" }), {
      target: { value: "mov" },
    });
    expect(screen.queryByText("Copying")).toBeNull();
    expect(screen.getByText("Moving")).toBeTruthy();
    fireEvent.change(screen.getByRole("searchbox", { name: "Search transfers" }), {
      target: { value: "zip" },
    });
    expect(screen.getByText("No transfers match")).toBeTruthy();
  });

  it("pauses and resumes the queue and clears finished transfers", async () => {
    seed([
      transfer("run", { state: "queued" }),
      transfer("ok", { state: "done", label: "Done one" }),
    ]);
    view();
    fireEvent.click(screen.getAllByRole("button", { name: "Pause queue" })[0]);
    expect(useTransfers.getState().paused).toBe(true);
    fireEvent.click(screen.getAllByRole("button", { name: "Resume queue" })[0]);
    expect(useTransfers.getState().paused).toBe(false);
    fireEvent.click(screen.getAllByRole("button", { name: "Clear finished" })[0]);
    expect(useTransfers.getState().order).toEqual(["run"]);
    await flush();
    expect(sent("jobs_clear_finished")).toHaveLength(1);
  });

  it("cancels, pauses and retries a transfer from its menu", async () => {
    const retry = vi.fn();
    seed([
      transfer("job", { jobId: "job", label: "Job copy" }),
      transfer("held", { jobId: "held", state: "paused", label: "Held copy" }),
      transfer("bad", { state: "failed", label: "Failed copy", retry }),
    ]);
    view();
    fireEvent.contextMenu(screen.getByText("Job copy"));
    fireEvent.click(await screen.findByRole("menuitem", { name: /Pause/ }));
    fireEvent.contextMenu(screen.getByText("Held copy"));
    fireEvent.click(await screen.findByRole("menuitem", { name: /Resume/ }));
    fireEvent.contextMenu(screen.getByText("Held copy"));
    fireEvent.click(await screen.findByRole("menuitem", { name: /Cancel/ }));
    fireEvent.contextMenu(screen.getByText("Failed copy"));
    fireEvent.click(await screen.findByRole("menuitem", { name: /Try again/ }));
    expect(retry).toHaveBeenCalled();
    await waitFor(() => expect(sent("jobs_pause")).toEqual([{ id: "job" }]));
    expect(sent("jobs_resume")).toEqual([{ id: "held" }]);
    expect(sent("jobs_cancel")).toEqual([{ id: "held" }]);
  });

  it("tries again what was started before a restart, where that can still be done", async () => {
    const actions = { compressPaths: vi.fn(async () => undefined) };
    seed([
      transfer("zip", {
        state: "failed",
        label: "Zip it",
        again: { kind: "compress", paths: ["/a"] },
      }),
      transfer("cloud", {
        state: "failed",
        label: "Cloud copy",
        again: {
          kind: "bring",
          op: "copy",
          from: { source: "removed", paths: ["x"] },
          into: { path: "/a" },
        },
      }),
    ]);
    render(
      <TooltipProvider>
        <PaneContext.Provider value={{ actions } as unknown as PaneAPI}>
          <TransfersView onClose={vi.fn()} />
        </PaneContext.Provider>
      </TooltipProvider>,
    );
    fireEvent.contextMenu(screen.getByText("Cloud copy"));
    expect(screen.queryByRole("menuitem", { name: /Try again/ })).toBeNull();
    fireEvent.contextMenu(screen.getByText("Zip it"));
    fireEvent.click(await screen.findByRole("menuitem", { name: /Try again/ }));
    expect(actions.compressPaths).toHaveBeenCalledWith(["/a"]);
  });
});
