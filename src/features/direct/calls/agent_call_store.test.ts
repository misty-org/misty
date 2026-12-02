import { renderHook, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

const ui = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty/ui", () => ui);
vi.mock("@/features/direct/api", () => ({ directAPI: {} }));
vi.mock("./call_keys", () => ({ newCallKey: vi.fn(), openRingKey: vi.fn(), sealForDm: vi.fn() }));
vi.mock("./call_room", () => ({ checkCallRoom: vi.fn() }));
vi.mock("./call_support", () => ({ callEncryptionSupported: () => true }));
vi.mock("@/features/direct/direct_data", () => ({ peekDm: () => undefined }));

const made = vi.hoisted(() => ({
  calls: [] as {
    open: ReturnType<typeof vi.fn>;
    end: ReturnType<typeof vi.fn>;
    onEnded: () => void;
    conversationId: string;
  }[],
  fail: false,
}));
vi.mock("./local_agent_call", () => {
  if (made.fail) throw new Error("no");
  return {
    LocalAgentCall: class {
      open = vi.fn(() => Promise.resolve());
      end = vi.fn(() => this.onEnded());
      constructor(
        readonly agent: unknown,
        readonly conversationId: string,
        readonly sees: boolean,
        readonly onEnded: () => void,
      ) {
        made.calls.push(this as never);
      }
    },
  };
});

import { useAgentCall, useAgentCallTranscript, useAnyCall } from "./agent_call_store";
import { useCallStore } from "./call_store";

const agent = { id: "ag_1", name: "Scout" } as never;

afterEach(() => {
  useAgentCall.setState({ call: null, starting: false, transcript: false });
  useCallStore.setState({ active: null });
  made.calls.length = 0;
  ui.notify.mockReset();
});

it("starts a call with an agent and opens it with video when asked", async () => {
  useAgentCall.getState().start({ agent, conversationId: "c1", video: true, sees: true });
  expect(useAgentCall.getState().starting).toBe(true);
  await waitFor(() => expect(useAgentCall.getState().call).not.toBeNull());
  expect(useAgentCall.getState().starting).toBe(false);
  expect(made.calls[0].open).toHaveBeenCalledWith(true);
  useAgentCall.getState().end();
  expect(useAgentCall.getState().call).toBeNull();
});

it("won't start a second call while one is on", async () => {
  useCallStore.setState({ active: { place: { kind: "dm", dmId: "d" } } as never });
  useAgentCall.getState().start({ agent, conversationId: "c1", video: false, sees: false });
  expect(ui.notify).toHaveBeenCalledWith({ message: "Leave the call you’re in first." });
  expect(useAgentCall.getState().starting).toBe(false);
});

it("ends the agent call when a people call starts", async () => {
  useAgentCall.getState().start({ agent, conversationId: "c1", video: false, sees: false });
  await waitFor(() => expect(useAgentCall.getState().call).not.toBeNull());
  useCallStore.setState({ active: { place: { kind: "dm", dmId: "d" } } as never });
  expect(made.calls[0].end).toHaveBeenCalled();
});

it("says which conversation is in a call and toggles its transcript", async () => {
  useAgentCall.getState().start({ agent, conversationId: "c1", video: false, sees: false });
  await waitFor(() => expect(useAgentCall.getState().call).not.toBeNull());
  const { result } = renderHook(() => ({
    here: useAgentCallTranscript("c1"),
    there: useAgentCallTranscript("c2"),
    any: useAnyCall(),
  }));
  expect(result.current.here.inCall).toBe(true);
  expect(result.current.there.inCall).toBe(false);
  expect(result.current.any).toBe(true);
  result.current.here.toggle();
  await waitFor(() => expect(result.current.here.shown).toBe(true));
});
