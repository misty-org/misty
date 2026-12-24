import { readFileSync } from "node:fs";
import { expect, it, vi } from "vitest";
import { listTerminalAgents } from "./terminal_catalog";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => "alice" }));

it("offers exactly the host's extra launchers while preserving structured engine ownership", async () => {
  const source = readFileSync("desktop/src-tauri/crates/protocol/terminal_catalog.rs", "utf8");
  const nativeIds = Array.from(source.matchAll(/=> "([\w-]+)" \["/g), (match) => match[1]);
  expect(nativeIds).toHaveLength(43);
  invoke.mockResolvedValueOnce([...nativeIds, "claude", "agy", "claude --args", "aider"]);
  const scope = JSON.stringify(["alice", "personal", "main", "alpha"]);
  const installed = await listTerminalAgents(scope);
  expect(invoke).toHaveBeenCalledWith("project_terminal_agent_list", {
    account: "alice",
    modeScope: scope,
  });
  expect(installed.map(({ id }) => id).sort()).toEqual(nativeIds.sort());
  expect(installed).toContainEqual({
    id: "claude-agent-teams",
    name: "Claude Agent Teams (in-process)",
  });
});

it("keeps a host without launcher support on the existing engine path", async () => {
  invoke.mockResolvedValueOnce([]);
  expect(await listTerminalAgents("scope")).toEqual([]);
});
