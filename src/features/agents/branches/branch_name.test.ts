import { beforeEach, describe, expect, it, vi } from "vitest";

const engine = vi.hoisted(() => ({
  reply: { text: "", error: undefined as string | undefined } as
    { text: string; error?: string } | Error,
  prompts: [] as string[],
}));
vi.mock("@/features/agents/engines/engine_run", () => ({
  runOnEngine: vi.fn(async (request: { prompt: string }) => {
    engine.prompts.push(request.prompt);
    if (engine.reply instanceof Error) throw engine.reply;
    return { runId: "run", ...engine.reply };
  }),
}));

import { branchSlugFromEngine, slugIn } from "./branch_name";

beforeEach(() => {
  engine.prompts.length = 0;
  engine.reply = { text: "" };
});

describe("the agent's branch name", () => {
  it("takes only a plain lowercase slug from the answer", () => {
    expect(slugIn("fix-login-redirect")).toBe("fix-login-redirect");
    expect(slugIn("`add-dark-mode`.\nBecause it adds dark mode.")).toBe("add-dark-mode");
    expect(slugIn("matt/fix-login")).toBe("fix-login");
    for (const bad of [
      "Fix Login",
      "fix_login",
      "../main",
      "-fix",
      "x",
      "fix--login",
      "",
      "a".repeat(41),
    ])
      expect(slugIn(bad)).toBeNull();
  });

  it("falls back to nothing when the engine fails, answers badly or there's nothing to name", async () => {
    const signal = new AbortController().signal;
    engine.reply = { text: "fix-the-login" };
    expect(await branchSlugFromEngine("The login page loops forever", signal)).toBe(
      "fix-the-login",
    );
    expect(engine.prompts[0]).toContain("The login page loops forever");
    engine.reply = { text: "Sure! Here's a name: Fix The Login" };
    expect(await branchSlugFromEngine("The login page loops forever", signal)).toBeNull();
    engine.reply = { text: "", error: "Sign in to Claude Code" };
    expect(await branchSlugFromEngine("The login page loops forever", signal)).toBeNull();
    engine.reply = new Error("Pick a default engine in Settings › Agents.");
    expect(await branchSlugFromEngine("The login page loops forever", signal)).toBeNull();
    expect(await branchSlugFromEngine("   ", signal)).toBeNull();
  });
});
