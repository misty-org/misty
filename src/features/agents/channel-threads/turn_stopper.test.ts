import { describe, expect, it } from "vitest";
import type { OpenedMessage } from "./thread_types";
import { mayStopTurn, maySteerHere } from "./turn_stopper";

function message(sender: string, kind: "person" | "agent"): OpenedMessage {
  return {
    nonce: `${sender}-${kind}`,
    row: {
      id: `${sender}-${kind}`,
      seq: 1,
      thread_id: "t1",
      sender_user_id: sender,
      runner_user_id: null,
      kind,
      reply_to: null,
      body: null,
      created_at: "",
    },
  } as OpenedMessage;
}

describe("who may stop a turn", () => {
  it("is the person who sent it, or who runs it", () => {
    const messages = [message("ana", "person"), message("ana", "agent"), message("ben", "person")];
    expect(mayStopTurn("ben", { lease_user_id: "ana" }, messages)).toBe(true);
    expect(mayStopTurn("ana", { lease_user_id: "ana" }, messages)).toBe(true);
    expect(mayStopTurn("cleo", { lease_user_id: "ana" }, messages)).toBe(false);
    expect(mayStopTurn("", { lease_user_id: "" }, messages)).toBe(false);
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
