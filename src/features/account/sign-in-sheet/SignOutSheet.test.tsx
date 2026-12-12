import { describe, expect, it } from "vitest";
import { signOutStopsLine } from "./SignOutSheet";

describe("signOutStopsLine", () => {
  it("says what signing out stops on this computer", () => {
    expect(signOutStopsLine(null)).toBe("");
    expect(signOutStopsLine({ runs: 0, turns: 0, terminals: 0 })).toBe("");
    expect(signOutStopsLine({ runs: 1, turns: 0, terminals: 0 })).toBe(
      "1 agent is working. Signing out stops it.",
    );
    expect(signOutStopsLine({ runs: 1, turns: 1, terminals: 1 })).toBe(
      "2 agents are working and 1 terminal is open. Signing out stops them.",
    );
    expect(signOutStopsLine({ runs: 0, turns: 0, terminals: 2 })).toBe(
      "2 terminals are open. Signing out closes them.",
    );
  });
});
