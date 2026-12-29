import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import type { ChatTurnNotice } from "./chat_turns";
import { followEndedChats, useChatEnded, useEndedChats } from "./ended_chats";
import { useWaitingAgents } from "./waiting_agents";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  heard: new Map<string, Set<(event: { payload: unknown }) => void>>(),
}));
vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (event: string, handler: (event: { payload: unknown }) => void) => {
    const handlers = mocks.heard.get(event) ?? new Set();
    mocks.heard.set(event, handlers.add(handler));
    return () => handlers.delete(handler);
  },
}));

const say = (event: string, payload?: unknown) =>
  act(async () => mocks.heard.get(event)?.forEach((handler) => handler({ payload })));
const notice = (payload: ChatTurnNotice) => say("misty://chat-turns", payload);
let agents: object[] = [];

beforeEach(() => {
  mocks.heard.clear();
  mocks.invoke.mockImplementation(async () => agents);
  agents = [];
  useEndedChats.setState({}, true);
});

it("knows the agents a chat waits for after a reload, and forgets them when they end", async () => {
  agents = [{ id: "a" }, { id: "b" }];
  const { result } = renderHook(() => useWaitingAgents("chat-1"));
  await waitFor(() => expect(result.current).toBe(2));
  expect(mocks.invoke).toHaveBeenCalledWith("host_chat_agents", { sessionId: "chat-1" });

  agents = [{ id: "b" }];
  await notice({ type: "chat_agents", session_id: "another" });
  expect(result.current).toBe(2);
  await notice({ type: "chat_agents", session_id: "chat-1" });
  expect(result.current).toBe(1);

  // The last one ended while the background program was away.
  agents = [];
  await say("misty://host-connected");
  expect(result.current).toBe(0);
});

it("says why a chat stopped until its owner writes in it again", async () => {
  const stop = followEndedChats();
  await notice({ type: "wake_ended", session_id: "chat-1", message: "It used up its time." });
  const run = (id: string, at: number, by_itself?: boolean) => ({
    run: {
      id,
      prompt: "",
      owner_user_id: "me",
      session_id: "chat-1",
      by_itself,
      created_at: new Date(at).toISOString(),
    },
  });
  const before = run("a", Date.now() - 5_000);
  const { result, rerender } = renderHook(({ runs }) => useChatEnded("chat-1", runs), {
    initialProps: { runs: [before] },
  });
  expect(result.current).toBe("It used up its time.");
  rerender({ runs: [before, run("b", Date.now() + 5_000, true)] });
  expect(result.current).toBe("It used up its time.");
  rerender({ runs: [before, run("c", Date.now() + 5_000)] });
  expect(result.current).toBe("");
  expect(useEndedChats.getState()).toEqual({});
  stop();
});
