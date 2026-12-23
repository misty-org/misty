import { describe, expect, it } from "vitest";
import { bindingPairMatchesEvent, scopesOverlap } from "./bindings";

describe("shortcut bindings", () => {
  it("matches either binding slot", () => {
    const event = new KeyboardEvent("keydown", { code: "KeyK", key: "k", ctrlKey: true });
    expect(bindingPairMatchesEvent({ primary: "Ctrl+P", alternate: "Ctrl+K" }, event)).toBe(true);
    expect(bindingPairMatchesEvent({ primary: "Ctrl+P", alternate: "Ctrl+J" }, event)).toBe(false);
  });

  it("recognizes overlapping context hierarchies", () => {
    expect(scopesOverlap("global", "tool:space")).toBe(true);
    expect(scopesOverlap("workspace", "tool:space")).toBe(true);
    expect(scopesOverlap("tool:space", "tool:space")).toBe(true);
  });
});
