import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { rememberSession, sessionIds, sessionKey } from "./workspace_sessions";
import { useWorkspaceSessions } from "./use_workspace_sessions";

const host = vi.hoisted(() => ({
  desktop: true,
  read: vi.fn(),
  control: vi.fn(),
  close: vi.fn(),
  listen: vi.fn(),
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => host.desktop }));
vi.mock("@/features/agents", () => ({
  readResourceSessions: host.read,
  controlResourceSession: host.control,
  useTerminalLive: () => ({}),
  TERMINAL_CLOSED_EVENT: "closed",
}));
vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ listen: host.listen }) }));
const key = sessionKey("mine", "w");
const session = {
  id: "mode-terminal-agent-a",
  workspace: "W",
  label: "A",
  agent: "claude",
  folder: "/linked",
  binding: "pending",
  state: "idle",
} as const;
beforeEach(() => {
  vi.resetAllMocks();
  host.desktop = true;
  rememberSession(key, session.id);
  host.listen.mockResolvedValue(host.close);
  host.read.mockResolvedValue([
    session,
    { ...session, id: "other-123" },
    { ...session, id: "mode-terminal-other" },
  ]);
});
afterEach(() => {
  cleanup();
  sessionStorage.removeItem(key);
});

it("refreshes the exact local inventory after a native exit, without automatic attachment", async () => {
  const { result } = renderHook(() => useWorkspaceSessions("mine", key));
  await waitFor(() => expect(result.current.sessions).toEqual([session]));
  expect(host.control).not.toHaveBeenCalled();
  const closed = host.listen.mock.calls[0]![1];
  act(() => closed({ payload: { id: "other-123" } }));
  expect(host.read).toHaveBeenCalledOnce();
  host.read.mockResolvedValue([]);
  act(() => closed({ payload: { id: session.id } }));
  await waitFor(() => expect(result.current.sessions).toEqual([]));
  expect(host.control).not.toHaveBeenCalled();
});
it("stops only a selected session, retaining its layout hint until the host confirms", async () => {
  const { result } = renderHook(() => useWorkspaceSessions("mine", key));
  await waitFor(() => expect(result.current.sessions).toEqual([session]));
  await expect(result.current.stop({ ...session, id: "other-shell" })).rejects.toThrow(
    "no longer attached",
  );
  expect(host.control).not.toHaveBeenCalled();
  host.control.mockRejectedValueOnce(new Error("Session changed"));
  await act(async () => expect(result.current.stop(session)).rejects.toThrow("changed"));
  expect(sessionIds(key)).toEqual([session.id]);
  await act(async () => {
    await result.current.stop(session);
  });
  expect(host.control).toHaveBeenCalledWith("mine", session, "end", expect.any(Function));
  expect(sessionIds(key)).toEqual([]);
  expect(result.current.sessions).toEqual([]);
});
it("rejects a stale stop after owner teardown", async () => {
  const { result, unmount } = renderHook(() => useWorkspaceSessions("mine", key));
  await waitFor(() => expect(result.current.sessions).toEqual([session]));
  const stop = result.current.stop;
  unmount();
  await expect(stop(session)).rejects.toThrow("no longer attached");
  expect(host.control).not.toHaveBeenCalled();
});

it("leaves a restored web-only workspace usable without reading native PTYs", async () => {
  host.desktop = false;
  const { result } = renderHook(() => useWorkspaceSessions("mine", key));
  await act(async () => result.current.refresh());
  expect(result.current.sessions).toEqual([]);
  expect(result.current.error).toBe(false);
  expect(host.listen).not.toHaveBeenCalled();
  expect(host.read).not.toHaveBeenCalled();
  expect(host.control).not.toHaveBeenCalled();
});
