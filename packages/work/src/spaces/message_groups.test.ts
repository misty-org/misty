import { describe, expect, it } from "vitest";
import { goesOn } from "./message_groups";

const at = (hours: number, minutes: number, day = 21) =>
  new Date(2026, 6, day, hours, minutes).getTime();

describe("goesOn", () => {
  const first = { author: "alex", at: at(19, 0) };
  it("keeps one author's messages together for seven minutes", () => {
    expect(goesOn(first, { author: "alex", at: at(19, 7) })).toBe(true);
    expect(goesOn(first, { author: "alex", at: at(19, 8) })).toBe(false);
  });
  it("starts again for another author, a reply, a new day and the first message", () => {
    expect(goesOn(first, { author: "sam", at: at(19, 1) })).toBe(false);
    expect(goesOn(first, { author: "alex", at: at(19, 1), reply: true })).toBe(false);
    expect(goesOn({ author: "alex", at: at(23, 59) }, { author: "alex", at: at(0, 1, 22) })).toBe(
      false,
    );
    expect(goesOn(undefined, first)).toBe(false);
  });
});
