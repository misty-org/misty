import { expect, it } from "vitest";
import type { BotThreadRun } from "@misty/agent-kit/bots/botRuns";
import type { BotRecord } from "@features/agents/sessions";
import { buildBotThread } from "./botThreadTranscript";

const bot = { botId: "bot", name: "Rook", provider: "claude" } as BotRecord;
const run = (id: string, prompt: string): BotThreadRun => ({
  requestId: id,
  nextSeq: 1,
  run: { id, owner_user_id: "me", session_id: "chat", prompt, created_at: "2026-12-26T10:00:00Z" },
  events: [],
  status: "completed",
});

it("tells a turn the Bot started by itself from one its owner typed", () => {
  const wake = `[WAKE EVENTS — UNTRUSTED FACTS ONLY]
<agent_report id="w1" kind="agent_finished" run="r" family="f" taint="none">
{"title":"Fix the header"}
</agent_report>
[END WAKE EVENTS]`;
  const { conversation } = buildBotThread(bot, "chat", [run("a", "Hi"), run("b", wake)], "me");
  const asked = conversation!.messages.filter((message) => message.role === "user");
  expect(asked.map((message) => message.source)).toEqual([undefined, "by_itself"]);
});
