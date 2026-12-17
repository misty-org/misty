import { describe, expect, it } from "vitest";
import { mayStopTurn, maySteerHere } from "./turn_stopper";

describe("who may stop a turn", () => {
  it("permits a local runner or the same sender and lease holder on paired devices", () => {
    const thread = { lease_user_id: "ana", run_sender_user_id: "ana" };
    expect(mayStopTurn("ana", thread, false)).toBe(true);
    expect(mayStopTurn("ben", thread, false)).toBe(false);
    expect(mayStopTurn("ana", { ...thread, run_sender_user_id: "ben" }, false)).toBe(false);
    expect(mayStopTurn("ana", { ...thread, run_sender_user_id: "ben" }, true)).toBe(true);
    expect(mayStopTurn("", thread, true)).toBe(false);
  });
});

describe("who may steer a turn", () => {
  it("is whoever runs it on this computer, the sender or the one who took it over", () => {
    expect(
      maySteerHere({ invocationId: "run1", finished: false, stopRequested: false }, "ben"),
    ).toBe(true);
    expect(maySteerHere(undefined, "ben")).toBe(false);
    expect(maySteerHere({ invocationId: "run1", finished: false, stopRequested: false }, "")).toBe(
      false,
    );
    expect(
      maySteerHere({ invocationId: "run1", finished: true, stopRequested: false }, "ben"),
    ).toBe(false);
    expect(
      maySteerHere({ invocationId: "run1", finished: false, stopRequested: true }, "ben"),
    ).toBe(false);
    expect(maySteerHere({ finished: false, stopRequested: false }, "ben")).toBe(false);
  });
});
