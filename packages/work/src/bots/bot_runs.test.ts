import { describe, expect, it } from "vitest";
import type { HostStreamEvent } from "../host/host_types";
import { helpersOf } from "../turns/turn_items";
import { botRunEvent, withEvent, withRun, type BotThreadState } from "./bot_runs";
import { buildStructuredTranscript } from "./structured_transcript";

const output = (data: Record<string, unknown>) =>
  ({
    event: "engine.output",
    session: "thread",
    output: {
      type: "item_upserted",
      data: { threadId: "thread", turnId: "run", ordinal: 0, ...data },
    },
  }) as unknown as HostStreamEvent;

const helper = (status: string, result?: string) =>
  output({
    id: "helper:1",
    type: "subagent",
    subagentId: "1",
    title: "Codex: Card check",
    prompt: "Fix the card check.",
    status,
    result,
  });

describe("agents a Bot starts", () => {
  it("shows each one with its latest state and its own steps", () => {
    let thread: BotThreadState = withRun(
      { botId: "bot", runs: [], activeRunId: null },
      { id: "run", owner_user_id: "me", session_id: "thread", prompt: "Fix the shop" },
      "request",
    );
    for (const event of [
      helper("running"),
      output({
        id: "helper:1:step",
        parentId: "helper:1",
        type: "tool",
        name: "read_file",
        status: "completed",
        input: {},
        pictures: [],
      }),
      helper("completed", "The card check is fixed."),
    ]) {
      const mapped = botRunEvent(event, "thread", "run", "me");
      expect(mapped?.kind).toBe("item");
      thread = withEvent(thread, "run", mapped!.kind, mapped!.payload);
    }

    const [entry] = thread.runs;
    const { turnItems } = buildStructuredTranscript({
      sessionId: "thread",
      title: "Developer",
      viewerUserId: "me",
      promptAuthor: { id: "me", name: "You", role: "human" },
      run: entry.run,
      events: entry.events,
      defaultAssistant: { id: "bot", name: "Developer", role: "bot", engine: "claude" },
    });
    const helpers = helpersOf(turnItems);
    expect(helpers).toHaveLength(1);
    expect(helpers[0]).toMatchObject({
      title: "Codex: Card check",
      state: "done",
      summary: "The card check is fixed.",
    });
    expect(helpers[0].steps).toHaveLength(1);
  });
});
