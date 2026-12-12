import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@/api/realtime/realtime_extras", () => ({ sendRealtimeMessage: vi.fn(() => true) }));
const runningHere = vi.hoisted(() => ({ runId: undefined as string | undefined }));
vi.mock("./thread_runner", () => ({ runningRunId: () => runningHere.runId }));
const invoke = vi.hoisted(() => vi.fn(async () => undefined));
vi.mock("@/native/invoke", () => ({ invoke }));

import { sendRealtimeMessage } from "@/api/realtime/realtime_extras";
import { baseTurnItems, useTurnItemsStore } from "@/features/agents/turns/turn_items_store";
import type { ItemOf } from "@/features/agents/turns/turn_item_types";
import {
  answerThreadApproval,
  answerWaitMs,
  mayAnswerTurn,
  readDecision,
  receiveAnswer,
  receiveRefusal,
  turnSenderOf,
} from "./thread_answers";
import type { ThreadEntry } from "./thread_store";

const entry = {
  messages: [
    { row: { id: "m1", kind: "person", sender_user_id: "ana", reply_to: null }, nonce: "n1" },
    {
      row: { id: "m2", kind: "agent", sender_user_id: "ana", reply_to: "m1" },
      nonce: "turn1",
      turn: { invocationId: "run1" },
    },
  ],
  place: { spaceId: "s", channelId: "c", projectId: "p", agentId: "a", threadId: "t" },
  live: {
    turn2: { nonce: "turn2", invocationId: "run2", userId: "ben", replyTo: "m3" },
  },
} as unknown as ThreadEntry;
entry.messages.push({
  row: { id: "m3", kind: "person", sender_user_id: "ben", reply_to: null },
  nonce: "n3",
} as unknown as ThreadEntry["messages"][number]);

const place = { spaceId: "s", channelId: "c", projectId: "p", agentId: "a", threadId: "t" };

const ask = (status: ItemOf<"approval_request">["status"]): ItemOf<"approval_request"> => ({
  id: "item:run2:approval_request:1",
  threadId: "t",
  turnId: "run2",
  ordinal: 1,
  status,
  type: "approval_request",
  requestId: "request:1",
  kind: "command",
  prompt: "Bash: ls",
  options: [],
});

afterEach(() => {
  vi.useRealTimers();
  useTurnItemsStore.setState({ byRun: {} });
});

describe("who answers a turn's cards", () => {
  it("is the person whose message the turn answers", () => {
    expect(turnSenderOf(entry, "run1")).toBe("ana");
    expect(turnSenderOf(entry, "run2")).toBe("ben");
    expect(mayAnswerTurn(entry, "run2", "ben", false)).toBe(true);
    expect(mayAnswerTurn(entry, "run2", "ana", false)).toBe(false);
  });

  it("or a member with Approve agent actions", () => {
    expect(mayAnswerTurn(entry, "run2", "ana", true)).toBe(true);
    expect(mayAnswerTurn(entry, "run2", "", true)).toBe(false);
  });

  it("or the person who took the turn over with Run it here", () => {
    expect(mayAnswerTurn(entry, "run2", "cleo", false, "cleo")).toBe(true);
    expect(mayAnswerTurn(entry, "run2", "cleo", false, "ben")).toBe(false);
    expect(mayAnswerTurn(entry, "run2", "cleo", false, null)).toBe(false);
    runningHere.runId = "run2";
    expect(mayAnswerTurn(entry, "run2", "cleo", false)).toBe(true);
    expect(mayAnswerTurn(entry, "run1", "cleo", false)).toBe(false);
    runningHere.runId = undefined;
  });

  it("sends an answer for a turn another computer runs through the Space", async () => {
    baseTurnItems("run2", [ask("waiting")]);
    const answering = answerThreadApproval(place, "run2", "request:1", {
      decision: "deny_with_note",
      note: "Use the other folder",
    });
    expect(sendRealtimeMessage).toHaveBeenCalledWith({
      type: "agent_answer",
      thread_id: "t",
      request_id: "request:1",
      decision: { decision: "deny_with_note", note: "Use the other folder" },
    });
    baseTurnItems("run2", [ask("completed")]);
    await expect(answering).resolves.toBeUndefined();
  });

  it("says so when the Space refuses the answer", async () => {
    const answering = answerThreadApproval(place, "run2", "request:1", { decision: "allow_once" });
    receiveRefusal("other-thread", "request:1", "forbidden");
    receiveRefusal("t", "request:1", "forbidden");
    await expect(answering).rejects.toThrow("You can't answer this agent's asks in this channel.");
  });

  it("gives the buttons back when nothing comes of the answer", async () => {
    vi.useFakeTimers();
    baseTurnItems("run2", [ask("waiting")]);
    const answering = answerThreadApproval(place, "run2", "request:1", { decision: "allow_once" });
    const failed = expect(answering).rejects.toThrow("Your answer didn't reach the agent.");
    vi.advanceTimersByTime(answerWaitMs);
    await failed;
  });

  it("doesn't wait when the answer couldn't be sent", async () => {
    vi.mocked(sendRealtimeMessage).mockReturnValueOnce(false);
    await expect(
      answerThreadApproval(place, "run2", "request:1", { decision: "deny" }),
    ).rejects.toThrow("You're offline");
  });

  it("records who answered when an answer comes through the Space", () => {
    runningHere.runId = "run2";
    receiveAnswer("t", "request:1", { decision: "allow_thread" }, "cleo");
    runningHere.runId = undefined;
    expect(invoke).toHaveBeenCalledWith("engine_answer_approval", {
      runId: "run2",
      requestId: "request:1",
      decision: { decision: "allow_thread" },
      byUser: "cleo",
    });
  });

  it("reads only answers Misty knows", () => {
    expect(readDecision({ decision: "allow_thread" })).toEqual({ decision: "allow_thread" });
    expect(readDecision({ decision: "deny_with_note", note: " " })).toEqual({ decision: "deny" });
    expect(readDecision({ decision: "approve_everything" })).toBeNull();
    expect(readDecision("allow_once")).toBeNull();
  });
});
