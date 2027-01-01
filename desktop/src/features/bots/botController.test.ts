import { beforeEach, describe, expect, it } from "vitest";
import type { ConversationTurn } from "@misty/live/conversation/savedTurns";
import type { QueuedMessage } from "@misty/agent-kit/host/queuedMessages";
import { useBotControllerStore } from "./botController";

const store = () => useBotControllerStore.getState();
const run = (id: string, prompt = "Hi") => ({
  id,
  owner_user_id: "me",
  session_id: "chat",
  prompt,
  created_at: "2026-12-26T10:00:00Z",
});
const turn = (id: string, status: ConversationTurn["status"]) =>
  ({ run: run(id), status, events: [], nextSeq: 1 }) as unknown as ConversationTurn;

describe("what a window shows of a Bot's conversations", () => {
  beforeEach(() => store().forget(["chat", "other"]));

  it("keeps conversations apart, so they can run side by side", () => {
    store().showSentRun("chat", run("queued_1"));
    store().showSentRun("other", run("queued_2"));
    expect(store().threads.chat?.activeRunId).toBe("queued_1");
    expect(store().threads.other?.activeRunId).toBe("queued_2");
  });

  it("shows a sent message once, before and after the server has its turn", () => {
    store().showSentRun("chat", run("queued_1"));
    store().showSentRun("chat", run("queued_1"));
    store().showSavedTurns("chat", [turn("queued_1", "running")]);
    expect(store().threads.chat?.runs).toHaveLength(1);
    expect(store().threads.chat?.runs[0]?.status).toBe("streaming");
  });

  it("stops saying Stopping when the run is over", () => {
    store().showSentRun("chat", run("queued_1"));
    store().setStopping("chat", "queued_1");
    store().showSavedTurns("chat", [turn("queued_1", "running")]);
    expect(store().stopping.chat).toBe("queued_1");
    store().showSavedTurns("chat", [turn("queued_1", "canceled")]);
    expect(store().stopping.chat).toBeNull();
    expect(store().threads.chat?.activeRunId).toBeNull();
  });

  it("says in the chat why the computer refused a message", () => {
    store().showSentRun("chat", run("queued_1"));
    store().setQueue("chat", [
      { id: "1", state: "refused", refusal: "Its card isn't signed." } as QueuedMessage,
    ]);
    const [entry] = store().threads.chat!.runs;
    expect(entry?.status).toBe("failed");
    expect(entry?.events.at(-1)?.payload).toEqual({ error: "Its card isn't signed." });
  });

  it("puts turns kept on this computer before the server's, once", () => {
    store().showSavedTurns("chat", [turn("queued_1", "completed")]);
    const old = {
      run: { ...run("hist_1"), created_at: "2026-12-01T10:00:00Z" },
      requestId: "h1",
      events: [],
      nextSeq: 1,
      status: "completed" as const,
    };
    store().seedBotRuns("chat", [old]);
    store().seedBotRuns("chat", [old]);
    expect(store().threads.chat?.runs.map((entry) => entry.run.id)).toEqual(["hist_1", "queued_1"]);
  });
});
