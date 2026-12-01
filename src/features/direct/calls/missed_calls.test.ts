import { beforeEach, expect, it } from "vitest";
import { useMissedCalls } from "./missed_calls";

beforeEach(() => useMissedCalls.setState({ byDm: {} }));

it("remembers the last missed call per conversation until it is seen", () => {
  const { miss, seen } = useMissedCalls.getState();
  miss("dm_1", { from: "ana", video: false, at: 1 });
  miss("dm_1", { from: "ana", video: true, at: 2 });
  miss("dm_2", { from: "ben", video: false, at: 3 });
  expect(useMissedCalls.getState().byDm.dm_1).toEqual({ from: "ana", video: true, at: 2 });
  seen("dm_1");
  expect(Object.keys(useMissedCalls.getState().byDm)).toEqual(["dm_2"]);
  const before = useMissedCalls.getState();
  seen("dm_9");
  expect(useMissedCalls.getState()).toBe(before);
});
