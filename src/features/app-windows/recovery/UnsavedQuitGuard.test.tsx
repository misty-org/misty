import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(async () => undefined),
  flush: vi.fn(async () => undefined),
  handler: undefined as undefined | ((event: { payload: unknown }) => Promise<void>),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (_name: string, handler: typeof mocks.handler) => {
    mocks.handler = handler;
    return () => undefined;
  }),
}));
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@/features/app-windows/recovery/recovery_storage", () => ({
  flushWorkspaceRecovery: mocks.flush,
}));
import { UnsavedQuitGuard } from "./UnsavedQuitGuard";

beforeEach(() => {
  mocks.invoke.mockClear();
  mocks.flush.mockReset().mockResolvedValue(undefined);
});
afterEach(cleanup);

async function hold(payload: { unsaved: number; closing: boolean }) {
  render(<UnsavedQuitGuard />);
  await act(async () => undefined);
  await act(async () => mocks.handler!({ payload }));
}

it("saves first and finishes quitting without asking when the save lands", async () => {
  await hold({ unsaved: 2, closing: false });
  expect(mocks.flush).toHaveBeenCalledTimes(1);
  expect(mocks.invoke).toHaveBeenCalledWith("app_quit_confirmed", { closing: false });
  expect(screen.queryByRole("alertdialog")).toBeNull();
});

it("asks before quitting when changes still cannot be saved", async () => {
  mocks.flush.mockRejectedValue(new Error("disk"));
  await hold({ unsaved: 2, closing: false });
  expect(mocks.invoke).not.toHaveBeenCalled();
  expect(screen.getByText("Some changes are not saved on this computer")).toBeTruthy();
  expect(screen.getByText(/2 changes exist only in this window/)).toBeTruthy();
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Quit anyway" })));
  expect(mocks.invoke).toHaveBeenCalledWith("app_quit_confirmed", { closing: false });
});

it("keeps Misty open when asked, and closes only the window when that was the request", async () => {
  mocks.flush.mockRejectedValue(new Error("disk"));
  await hold({ unsaved: 1, closing: true });
  expect(screen.getByRole("button", { name: "Close anyway" })).toBeTruthy();
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Keep Misty open" })));
  expect(mocks.invoke).not.toHaveBeenCalled();
  expect(screen.queryByText("Some changes are not saved on this computer")).toBeNull();
});

it("asks whether to keep agents running and passes the answer on", async () => {
  await hold({ unsaved: 0, closing: false, runs: 2, terminals: 1 } as never);
  expect(mocks.flush).not.toHaveBeenCalled();
  expect(mocks.invoke).not.toHaveBeenCalled();
  expect(screen.getByText("Keep agents running?")).toBeTruthy();
  expect(
    screen.getByText(
      "2 agents are working and 1 terminal is open. They can keep going after Misty quits.",
    ),
  ).toBeTruthy();
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Keep running" })));
  expect(mocks.invoke).toHaveBeenCalledWith("app_quit_confirmed", { closing: false, runs: "keep" });
});

it("stops the runs when asked to, and asks nothing for a window that only closes", async () => {
  await hold({ unsaved: 0, closing: false, runs: 1, terminals: 0 } as never);
  expect(screen.getByText("1 agent is working. It can keep going after Misty quits.")).toBeTruthy();
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Stop and quit" })));
  expect(mocks.invoke).toHaveBeenCalledWith("app_quit_confirmed", { closing: false, runs: "stop" });
  cleanup();
  mocks.invoke.mockClear();
  await hold({ unsaved: 0, closing: true, runs: 3, terminals: 0 } as never);
  expect(mocks.invoke).toHaveBeenCalledWith("app_quit_confirmed", { closing: true });
});

it("says a thread's turn stops and only offers to quit when nothing can keep going", async () => {
  await hold({ unsaved: 0, closing: false, runs: 0, turns: 1, terminals: 0 } as never);
  expect(screen.getByText("Quit Misty?")).toBeTruthy();
  expect(screen.getByText("1 agent's turn in a thread stops when Misty quits.")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Keep running" })).toBeNull();
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Quit" })));
  expect(mocks.invoke).toHaveBeenCalledWith("app_quit_confirmed", { closing: false, runs: "stop" });
});

it("asks when Misty can't tell whether its agents are working", async () => {
  await hold({ unsaved: 0, closing: false, runs: 0, terminals: 0, unsure: true } as never);
  expect(screen.getByText("Keep agents running?")).toBeTruthy();
  expect(
    screen.getByText(
      "Misty couldn't check on its agents. Any that are working can keep going after Misty quits.",
    ),
  ).toBeTruthy();
});

it("asks about runs after unsaved changes are let go", async () => {
  mocks.flush.mockRejectedValue(new Error("disk"));
  await hold({ unsaved: 1, closing: false, runs: 1, terminals: 0 } as never);
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Quit anyway" })));
  expect(mocks.invoke).not.toHaveBeenCalled();
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Cancel" })));
  expect(mocks.invoke).not.toHaveBeenCalled();
  expect(screen.queryByText("Keep agents running?")).toBeNull();
});
