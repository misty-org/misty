import { expect, it } from "vitest";
import { copiedParts, joinedParts } from "./copied_parts";

it.each([
  ["", ["a\n"]],
  ["a\nb\nc", ["a\nB\nc", "a\nb\nc"]],
  ["a\n\n\nb\n", ["a\n\nb\n", "\n\nx\n"]],
  ["c\na\n", ["a\nb\nc\n"]],
])("puts %j together from other texts", (text, sources) => {
  const parts = copiedParts(text, sources);
  expect(parts && joinedParts(parts, sources)).toBe(text);
});

it("says when a line is nowhere else, or no longer is", () => {
  expect(copiedParts("a\nmine\n", ["a\n"])).toBeUndefined();
  expect(copiedParts("a", ["a\n"])).toBeUndefined();
  expect(joinedParts([[0, 0, 3]], ["a\n"])).toBeUndefined();
  expect(joinedParts([[1, 0, 1]], ["a\n"])).toBeUndefined();
});
