import { expect, it } from "vitest";
import { agentIdOf, hasChat } from "./engine_names";

it("offers a chat only with agents Misty can supervise", () => {
  for (const id of ["claude", "gemini", "opencode", "fx", "pi", "qwen", "copilot", "opencode2"])
    expect(hasChat(id), id).toBe(true);
  for (const id of ["muse", "amp", "aider", "crush", "claude-agent-teams"])
    expect(hasChat(id), id).toBe(false);
});

it("knows an agent by the name its program reports", () => {
  expect(agentIdOf("Qwen")).toBe("qwen-code");
  expect(agentIdOf("claude-code")).toBe("claude");
  expect(agentIdOf("droid")).toBe("droid");
});
