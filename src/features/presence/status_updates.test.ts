import { renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const realtime = vi.hoisted(() => {
  const handlers = new Map<string, (message: Record<string, unknown>) => void>();
  const openers: (() => void)[] = [];
  return {
    handlers,
    openers,
    onRealtimeMessage: vi.fn(
      (type: string, handler: (message: Record<string, unknown>) => void) => {
        handlers.set(type, handler);
        return () => handlers.delete(type);
      },
    ),
    onRealtimeOpen: vi.fn((handler: () => void) => {
      openers.push(handler);
      return () => openers.splice(openers.indexOf(handler), 1);
    }),
    sendRealtimeMessage: vi.fn(),
  };
});
vi.mock("@/features/spaces", () => realtime);
vi.mock("./api", () => ({
  presenceAPI: { statuses: vi.fn(), myStatus: vi.fn(), setMyStatus: vi.fn() },
}));

import { presenceAPI } from "./api";
import { useCustomStatus, usePresence, useStatusStore, useStatusUpdates } from "./status_store";

const api = vi.mocked(presenceAPI);

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
  api.statuses.mockResolvedValue([{ user_id: "ana", status: "online" }]);
  api.myStatus.mockResolvedValue({ chosen: "online" });
  realtime.sendRealtimeMessage.mockClear();
  useStatusStore.setState({ byUser: {}, mine: { chosen: "online" }, idle: false });
});

afterEach(() => {
  vi.useRealTimers();
});

it("does nothing while signed out", () => {
  renderHook(() => useStatusUpdates(undefined));
  expect(api.statuses).not.toHaveBeenCalled();
});

it("loads statuses and takes updates pushed over realtime", async () => {
  const { unmount } = renderHook(() => useStatusUpdates("me"));
  await vi.advanceTimersByTimeAsync(0);
  expect(useStatusStore.getState().byUser.ana?.status).toBe("online");

  realtime.handlers.get("status")?.({ status: { user_id: "ben", status: "dnd" } });
  realtime.handlers.get("status")?.({ status: {} });
  realtime.handlers.get("status.mine")?.({ status: { chosen: "invisible" } });
  realtime.handlers.get("status.mine")?.({});
  expect(useStatusStore.getState().byUser.ben?.status).toBe("dnd");
  expect(useStatusStore.getState().mine.chosen).toBe("invisible");

  unmount();
  expect(useStatusStore.getState().byUser).toEqual({});
  expect(useStatusStore.getState().mine).toEqual({ chosen: "online" });
  expect(realtime.handlers.size).toBe(0);
});

it("goes idle after ten quiet minutes and back on activity, telling the server each time", async () => {
  renderHook(() => useStatusUpdates("me"));
  await vi.advanceTimersByTimeAsync(10 * 60_000);
  expect(useStatusStore.getState().idle).toBe(true);
  expect(realtime.sendRealtimeMessage).toHaveBeenLastCalledWith({ type: "activity", idle: true });

  window.dispatchEvent(new Event("keydown"));
  expect(useStatusStore.getState().idle).toBe(false);
  expect(realtime.sendRealtimeMessage).toHaveBeenLastCalledWith({ type: "activity", idle: false });
});

it("reports its activity and reloads when the connection opens again", async () => {
  renderHook(() => useStatusUpdates("me"));
  await vi.advanceTimersByTimeAsync(0);
  api.statuses.mockClear();
  realtime.openers.at(-1)?.();
  expect(realtime.sendRealtimeMessage).toHaveBeenCalledWith({ type: "activity", idle: false });
  expect(api.statuses).toHaveBeenCalledTimes(1);
});

it("reads someone's presence and custom status", () => {
  useStatusStore.setState({
    byUser: { ana: { user_id: "ana", status: "idle", custom_emoji: "🌴", custom_text: "Away" } },
  });
  expect(renderHook(() => usePresence("ana")).result.current).toBe("idle");
  expect(renderHook(() => usePresence("ben")).result.current).toBe("offline");
  expect(renderHook(() => usePresence(undefined)).result.current).toBe("offline");
  expect(renderHook(() => useCustomStatus("ana")).result.current).toBe("🌴 Away");
  expect(renderHook(() => useCustomStatus(undefined)).result.current).toBe("");
});
