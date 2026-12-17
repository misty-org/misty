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

async function hold(payload: {
  unsaved: number;
  workspaceFiles?: number;
  closing: boolean;
  runs?: number;
  turns?: number;
  terminals?: number;
  unsure?: boolean;
}) {
  render(<UnsavedQuitGuard />);
  await act(async () => undefined);
  await act(async () => mocks.handler!({ payload }));
}

async function choose(name: string) {
  await act(async () => fireEvent.click(screen.getByRole("button", { name })));
}

it("offers both choices even when idle and cancels without quitting", async () => {
  await hold({ unsaved: 0, closing: false });
  expect(screen.getByRole("dialog", { name: "Quit Misty?" })).toBeTruthy();
  expect(screen.getByText(/including misty-agents/)).toBeTruthy();
  expect(screen.getByRole("button", { name: "Hide Misty" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Stop and quit" })).toBeTruthy();
  await choose("Cancel");
  expect(mocks.invoke).not.toHaveBeenCalled();
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("hides without interrupting work and dismisses the prompt for reopening", async () => {
  await hold({ unsaved: 2, closing: false, runs: 2, turns: 1, terminals: 1 });
  expect(screen.getByText("3 agents are working. 1 terminal is open.")).toBeTruthy();
  await choose("Hide Misty");
  expect(mocks.flush).not.toHaveBeenCalled();
  expect(mocks.invoke).toHaveBeenCalledWith("app_quit_confirmed", { closing: false, runs: "hide" });
  expect(screen.queryByRole("dialog")).toBeNull();
  await act(async () => mocks.handler!({ payload: { unsaved: 0, closing: false } }));
  expect(screen.getByText("Quit Misty?")).toBeTruthy();
});

it("saves before stopping even if the host status is unknown", async () => {
  await hold({ unsaved: 2, closing: false, unsure: true });
  expect(screen.getByText(/couldn’t check which agents/)).toBeTruthy();
  expect(mocks.invoke).not.toHaveBeenCalled();
  await choose("Stop and quit");
  expect(mocks.flush).toHaveBeenCalledTimes(1);
  expect(mocks.invoke).toHaveBeenCalledWith("app_quit_confirmed", { closing: false, runs: "stop" });
});

it("requires confirmation before discarding changes that failed to save", async () => {
  mocks.flush.mockRejectedValue(new Error("disk"));
  await hold({ unsaved: 2, closing: false });
  await choose("Stop and quit");
  expect(mocks.invoke).not.toHaveBeenCalled();
  expect(screen.getByText(/2 changes exist only in this window/)).toBeTruthy();
  await choose("Quit anyway");
  expect(mocks.invoke).toHaveBeenCalledWith("app_quit_confirmed", { closing: false, runs: "stop" });
});

it("keeps the app open when the user cancels after a failed save", async () => {
  mocks.flush.mockRejectedValue(new Error("disk"));
  await hold({ unsaved: 1, closing: false });
  await choose("Stop and quit");
  await choose("Keep Misty open");
  expect(mocks.invoke).not.toHaveBeenCalled();
  expect(screen.queryByRole("alertdialog")).toBeNull();
});

it("closes only the requested secondary window", async () => {
  await hold({ unsaved: 1, closing: true, runs: 3 });
  expect(mocks.flush).toHaveBeenCalledTimes(1);
  expect(mocks.invoke).toHaveBeenCalledWith("app_quit_confirmed", { closing: true });
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("protects unsaved changes when closing a secondary window", async () => {
  mocks.flush.mockRejectedValue(new Error("disk"));
  await hold({ unsaved: 1, closing: true });
  expect(mocks.invoke).not.toHaveBeenCalled();
  await choose("Close anyway");
  expect(mocks.invoke).toHaveBeenCalledWith("app_quit_confirmed", { closing: true });
});

it("allows retrying a failed hide", async () => {
  mocks.invoke.mockRejectedValueOnce("Could not hide Misty");
  await hold({ unsaved: 0, closing: false });
  await choose("Hide Misty");
  expect(screen.getByRole("alert").textContent).toBe("Could not hide Misty");
  await choose("Hide Misty");
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("keeps a dirty secondary window open until the person confirms discard", async () => {
  await hold({ unsaved: 0, workspaceFiles: 1, closing: true });
  expect(mocks.invoke).not.toHaveBeenCalled();
  expect(screen.getByText(/workspace window has unsaved file edits/)).toBeTruthy();
  await choose("Keep Misty open");
  expect(mocks.invoke).not.toHaveBeenCalled();
  await act(async () =>
    mocks.handler!({ payload: { unsaved: 0, workspaceFiles: 1, closing: true } }),
  );
  await choose("Close anyway");
  expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith("app_quit_confirmed", {
    closing: true,
    discardWorkspaceFiles: true,
  });
});

it("still warns about file edits in other windows after flushing the normal recovery queue", async () => {
  await hold({ unsaved: 1, workspaceFiles: 2, closing: false });
  await choose("Stop and quit");
  expect(mocks.flush).toHaveBeenCalledOnce();
  expect(screen.getByText(/2 workspace windows have unsaved file edits/)).toBeTruthy();
  expect(mocks.invoke).not.toHaveBeenCalled();
  await choose("Quit anyway");
  expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith("app_quit_confirmed", {
    closing: false,
    runs: "stop",
    discardWorkspaceFiles: true,
  });
});
