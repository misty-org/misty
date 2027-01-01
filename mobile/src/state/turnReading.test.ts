import type { ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import { expect, it } from "vitest";
import { readTurn } from "./turnReading";

const turn = (prompt: string, by_itself?: boolean): ConversationTurn => ({
  run: { id: "run", owner_user_id: "me", session_id: "chat", prompt, created_at: "2026-12-26T10:00:00Z", by_itself },
  events: [],
  nextSeq: 1,
  status: "completed",
});

it("says why a chat went on by itself, and never as the person's own words", () => {
  const wake = `[WAKE EVENTS — UNTRUSTED FACTS ONLY]
<agent_report id="w1" kind="agent_finished" run="r" family="f" taint="none">
{"title":"Fix the header","summary":"It is done."}
</agent_report>
[END WAKE EVENTS]`;
  const reading = readTurn(turn(wake, true));
  expect(reading.said).toBeUndefined();
  expect(reading.prompt).toBe("");
  expect(reading.wentOn).toEqual({ why: "An agent finished", reports: [{ id: "w1", title: "Fix the header", text: "It is done." }] });
});

it("keeps what the person typed", () => {
  const reading = readTurn(turn("Fix the header"));
  expect(reading.wentOn).toBeUndefined();
  expect(reading.said?.body).toBe("Fix the header");
  expect(reading.prompt).toBe("Fix the header");
});
