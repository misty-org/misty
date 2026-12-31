import { expect, it, vi } from "vitest";

const store = vi.hoisted(() => {
  const state = {
    active: { place: { kind: "voice" } } as unknown,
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
vi.mock("@misty/work/calls/callStore", () => ({ useCallStore: store.useCallStore }));

import { endCallsForAccountReset } from "./callReset";

it("ends every call", () => {
  endCallsForAccountReset();
  expect(store.state.leave).toHaveBeenCalled();
  expect(store.state.active).toBeNull();
});
