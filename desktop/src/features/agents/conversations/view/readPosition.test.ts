import { expect, it } from "vitest";
import type { GlobalAiMessage } from "@misty/agent-kit/conversation/conversationTypes";
import { firstUnseen } from "./readPosition";

const at = (minute: number) => `2026-10-05T12:${String(minute).padStart(2, "0")}:00Z`;
const message = (
  id: string,
  role: GlobalAiMessage["role"],
  minute: number,
  extra: Partial<GlobalAiMessage> = {},
): GlobalAiMessage => ({
  id,
  role,
  mode: "ask",
  content: id,
  createdAt: at(minute),
  state: "completed",
  ...extra,
});
const chat = [
  message("ask", "user", 1),
  message("answer", "assistant", 1),
  message("wake", "user", 10, { source: "by_itself" }),
  message("report", "assistant", 10),
];
const away = { back: Date.parse(at(20)), ended: false };

it("marks the first message that came while nobody looked", () => {
  expect(firstUnseen(chat, { ...away, seen: { id: "answer", at: at(1) } })).toBe("wake");
  expect(firstUnseen(chat, { ...away, seen: { id: "report", at: at(10) } })).toBeUndefined();
});

it("never marks what the person asked, or what came after they were back", () => {
  const asked = [...chat, message("again", "user", 15), message("done", "assistant", 15)];
  const seen = { id: "report", at: at(10) };
  expect(firstUnseen(asked, { ...away, seen })).toBe("done");
  expect(firstUnseen(asked, { seen, back: Date.parse(at(12)), ended: false })).toBeUndefined();
});

it("marks a reply that ended meanwhile, and finds its place when the last one seen isn't loaded", () => {
  expect(firstUnseen(chat, { ...away, ended: true, seen: { id: "report", at: at(10) } })).toBe(
    "report",
  );
  expect(firstUnseen(chat.slice(2), { ...away, seen: { id: "answer", at: at(1) } })).toBe("wake");
});
