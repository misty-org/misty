import { readFileSync } from "node:fs";
import { expect, it, vi } from "vitest";
import { hasChat } from "@misty/work/engines/engine_names";
import { listTerminalAgents } from "./terminal_catalog";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => "alice" }));

it("offers exactly the extra agents the host looks for, and each has a chat", async () => {
  const source = readFileSync("desktop/src-tauri/src/project/terminal/workspace_agent.rs", "utf8");
  const nativeIds = Array.from(source.matchAll(/^ {4}\("([\w-]+)", &\[/gm), (match) => match[1]!);
  expect(nativeIds).toHaveLength(28);
  expect(nativeIds.filter((id) => !hasChat(id))).toEqual([]);
  invoke.mockResolvedValueOnce([...nativeIds, "claude", "agy", "claude --args"]);
  const scope = JSON.stringify(["alice", "personal", "main", "alpha"]);
  const installed = await listTerminalAgents(scope);
  expect(invoke).toHaveBeenCalledWith("project_terminal_agent_list", {
    account: "alice",
    modeScope: scope,
  });
  expect(installed.map(({ id }) => id).sort()).toEqual(nativeIds.sort());
  expect(installed).toContainEqual({ id: "opencode", name: "OpenCode" });
});

it("offers no extra agents when the host finds none", async () => {
  invoke.mockResolvedValueOnce([]);
  expect(await listTerminalAgents("scope")).toEqual([]);
});
