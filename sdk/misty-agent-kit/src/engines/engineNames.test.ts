import { expect, it } from "vitest";
import { agentIdOf, CHAT_ENGINES, engineName, hasChat } from "./engineNames";

it("offers a chat only with agents Misty can supervise", () => {
  for (const id of [
    "claude",
    "gemini",
    "opencode",
    "fx",
    "pi",
    "qwen",
    "copilot",
    "opencode2",
    "qodercli",
    "crush",
    "amp",
    "muse",
  ])
    expect(hasChat(id), id).toBe(true);
  for (const id of ["aider", "claude-agent-teams"]) expect(hasChat(id), id).toBe(false);
});

it("knows an agent by the name its program reports", () => {
  expect(agentIdOf("Qwen")).toBe("qwen-code");
  expect(agentIdOf("claude-code")).toBe("claude");
  expect(agentIdOf("droid")).toBe("droid");
});

it("has a name for every agent it offers", () => {
  for (const id of CHAT_ENGINES) if (id !== "fx") expect(engineName(id), id).not.toBe(id);
});
