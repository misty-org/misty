import { expect, it, vi } from "vitest";

const keys = vi.hoisted(() => ({ forgetPublishedCallKey: vi.fn() }));
vi.mock("./call_keys", () => keys);
const store = vi.hoisted(() => {
  const state = {
    active: { place: { kind: "voice" } } as unknown,
    incoming: {} as unknown,
    leave: vi.fn(),
  };
  return {
    state,
    useCallStore: {
      getState: () => state,
      setState: vi.fn((next: object) => Object.assign(state, next)),
    },
  };
});
vi.mock("./call_store", () => ({ useCallStore: store.useCallStore }));
const agent = vi.hoisted(() => ({ end: vi.fn() }));
vi.mock("./agent_call_store", () => ({ useAgentCall: { getState: () => agent } }));

import { endCallsForAccountReset } from "./call_reset";

it("ends every call and forgets this account's published call key", () => {
  endCallsForAccountReset();
  expect(agent.end).toHaveBeenCalled();
  expect(store.state.leave).toHaveBeenCalled();
  expect(store.state.active).toBeNull();
  expect(store.state.incoming).toBeNull();
  expect(keys.forgetPublishedCallKey).toHaveBeenCalled();
});
