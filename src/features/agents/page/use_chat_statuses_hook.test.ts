import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const runEvents = vi.hoisted(() => ({ watchers: new Set<() => void>() }));
const activity = vi.hoisted(() => vi.fn());

vi.mock("@/features/agents/agents_runtime", () => ({ runtimeAiAPI: { activity } }));
vi.mock("@/features/agents/personal/agent_account", () => ({
  useAgentAccountId: () => "account-1",
}));
vi.mock("@/features/agents/runs/local-run/local_run_events", () => ({
  watchAllRunEvents: (watcher: () => void) => {
    runEvents.watchers.add(watcher);
    return () => runEvents.watchers.delete(watcher);
  },
}));

import { agoWords, useChatStatuses } from "./use_chat_statuses";

beforeEach(() => {
  runEvents.watchers.clear();
  activity.mockReset();
});

afterEach(() => {
  vi.useRealTimers();
});

it("shows each chat's newest top-level run as its status", async () => {
  activity.mockResolvedValue({
    entries: [
      { conversation_id: "a", updated_at: "2026-11-01T10:00:00Z", state: "completed" },
      { conversation_id: "a", updated_at: "2026-11-01T11:00:00Z", state: "running" },
      { conversation_id: "a", updated_at: "2026-11-01T09:00:00Z", state: "failed" },
      { conversation_id: "b", updated_at: "2026-11-01T10:00:00Z", state: "awaiting_intervention" },
      {
        conversation_id: "c",
        parent_run_id: "p",
        updated_at: "2026-11-01T10:00:00Z",
        state: "failed",
      },
      { updated_at: "2026-11-01T10:00:00Z", state: "failed" },
    ],
  });
  const { result } = renderHook(() => useChatStatuses());
  await waitFor(() => expect(result.current).toEqual({ a: "working", b: "needs-you" }));
});

it("refreshes shortly after a run event and stops listening when unmounted", async () => {
  activity.mockResolvedValueOnce({ entries: [] });
  const { result, unmount } = renderHook(() => useChatStatuses());
  await waitFor(() => expect(activity).toHaveBeenCalledTimes(1));
  vi.useFakeTimers();
  activity.mockResolvedValueOnce({
    entries: [{ conversation_id: "a", updated_at: "2026-11-01T10:00:00Z", state: "failed" }],
  });
  act(() => {
    for (const watcher of runEvents.watchers) watcher();
    for (const watcher of runEvents.watchers) watcher();
  });
  await act(async () => {
    await vi.advanceTimersByTimeAsync(600);
  });
  expect(activity).toHaveBeenCalledTimes(2);
  expect(result.current).toEqual({ a: "failed" });
  unmount();
  expect(runEvents.watchers.size).toBe(0);
});

it("keeps the statuses it has when the activity can't be read", async () => {
  activity.mockRejectedValue(new Error("offline"));
  const { result } = renderHook(() => useChatStatuses());
  await waitFor(() => expect(activity).toHaveBeenCalled());
  expect(result.current).toEqual({});
});

it("words how long ago something happened", () => {
  const now = Date.parse("2026-11-11T12:00:00Z");
  expect(agoWords("2026-11-11T11:59:50Z", now)).toBe("just now");
  expect(agoWords("2026-11-11T11:50:00Z", now, "Edited")).toBe("Edited 10m ago");
  expect(agoWords("2026-10-01T12:00:00Z", now)).toMatch(/^on /);
  expect(agoWords("nope", now)).toBe("");
});
