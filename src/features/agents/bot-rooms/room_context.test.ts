import { it, expect } from "vitest";
import {
  roomHistory,
  quoteHistory,
  unseenHistory,
  reviewedPrompt,
  staleHistory,
  historyKey,
  priorQuotes,
} from "./room_context";
import type { Room, BotReply } from "./room_records";

const reply = (id: string, text: string, phase: BotReply["phase"] = "completed"): BotReply => ({
  id,
  name: id,
  text,
  engine: "codex",
  phase,
});
const room: Room = {
  id: "r",
  name: "review",
  revision: "v",
  mode: "all",
  botIds: ["a", "b"],
  savedAt: 1,
  turns: [
    { id: "old", prompt: "First request", replies: [reply("a", "First result")] },
    {
      id: "last",
      prompt: "Second request",
      replies: [reply("a", "other answer"), reply("b", "own answer"), reply("removed", "stale")],
    },
    {
      id: "fresh",
      prompt: "Try again",
      replies: [reply("a", "partial answer", "stopped"), reply("b", "error", "failed")],
    },
  ],
};
it("proposes only other completed replies and new requests since this member last replied", () => {
  const lines = roomHistory(room);
  expect(lines.map((l) => l.text)).toEqual([
    "First request",
    "First result",
    "Second request",
    "other answer",
    "own answer",
    "Try again",
  ]);
  const picks = unseenHistory(room, lines, "b");
  expect(lines.filter((line) => picks.has(historyKey(line.ref))).map((l) => l.text)).toEqual([
    "other answer",
    "Try again",
  ]);
  const oversized = { ...lines[0], text: "x".repeat(24000) };
  expect(quoteHistory([oversized])).toBe("");
  expect(unseenHistory(room, [...lines, oversized], "new").size).toBe(0);
});
it("validates exact source data, recipients, room and revision at dispatch", () => {
  const lines = roomHistory(room).slice(1, 2);
  const review = {
    roomId: room.id,
    revision: room.revision,
    ids: ["b"],
    references: [lines[0].ref],
    agents: [],
    text: quoteHistory(lines),
    source: lines[0].ref,
  };
  expect(reviewedPrompt(room, review, ["b"], "Check")).toContain("First result");
  for (const change of [
    { revision: "other" },
    { roomId: "x" },
    { text: "tampered" },
    { ids: ["a", "b"] },
    { references: [] },
  ])
    expect(() => reviewedPrompt(room, { ...review, ...change }, ["b"], "Check")).toThrow(
      staleHistory,
    );
  expect(() => reviewedPrompt({ ...room, botIds: ["b"] }, review, ["b"], "Check")).toThrow(
    staleHistory,
  );
});

it("can inspect a historical handoff after its author leaves without offering the old answer or later turns to another bot", () => {
  const edited = {
    ...room,
    botIds: ["b"],
    turns: room.turns.map((turn) => ({
      ...turn,
      history: [{ turnId: "last", botId: "a" }],
    })),
  };
  expect(priorQuotes(edited)).toEqual([
    undefined,
    undefined,
    expect.stringContaining("other answer"),
  ]);
  expect(roomHistory(edited).map((line) => line.text)).not.toContain("other answer");
});
