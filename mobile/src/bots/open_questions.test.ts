import { expect, it } from "vitest";
import { isOpenQuestion } from "./open_questions";

it("leaves out what was answered and what nobody waits for anymore", () => {
  const now = Date.parse("2026-12-26T10:00:00Z");
  expect(isOpenQuestion({ state: "pending", expires_at: "2026-12-26T10:30:00Z" }, now)).toBe(true);
  expect(isOpenQuestion({ state: "pending", expires_at: "2026-12-26T09:59:00Z" }, now)).toBe(false);
  expect(isOpenQuestion({ state: "answered", expires_at: "2026-12-26T10:30:00Z" } as unknown as Parameters<typeof isOpenQuestion>[0], now)).toBe(false);
});
