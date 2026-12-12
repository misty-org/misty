import { beforeEach, describe, expect, it, vi } from "vitest";

const document = vi.hoisted(() => ({ agent: {} as Record<string, unknown> }));
vi.mock("@/features/settings", () => ({
  useSettingsStore: { getState: () => ({ settings: { document } }) },
}));

import { turnLimits } from "./turn_limits";

beforeEach(() => {
  document.agent = {};
});

describe("a run's caps and auto-resume come from Settings › Agents", () => {
  it("sends nothing while no cap is set", () => {
    expect(turnLimits("claude")).toEqual({ caps: undefined, resumeAfterLimit: false });
  });

  it("gives Claude Code tokens and cost, Codex tokens only, and Grok neither", () => {
    document.agent = { turn_token_cap: 50_000.4, turn_cost_cap_usd: 2.5, resume_after_limit: true };
    expect(turnLimits("claude")).toEqual({
      caps: { turnTokens: 50_000, turnCostUsd: 2.5 },
      resumeAfterLimit: true,
    });
    expect(turnLimits("codex").caps).toEqual({ turnTokens: 50_000 });
    expect(turnLimits("grok").caps).toBeUndefined();
    expect(turnLimits("agy").caps).toBeUndefined();
  });

  it("ignores a cap that isn't a positive number", () => {
    document.agent = { turn_token_cap: -3, turn_cost_cap_usd: "4" };
    expect(turnLimits("claude").caps).toBeUndefined();
  });
});
