import { cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { useAgentDirectory } from "./agent_directory";

const list = vi.hoisted(() => vi.fn());
vi.mock("@/features/agents", () => ({
  spaceAgentsAPI: { list },
  spaceAgentsChangedEvent: "directory:changed",
}));
vi.mock("@/features/app-windows", () => ({ useWorkspaceViewShown: () => true }));
vi.mock("@/api/realtime/realtime_extras", () => ({
  onRealtimeConnection: () => () => {},
  onRealtimeMessage: () => () => {},
}));
vi.mock("@/features/engine-config/channels", () => ({ ENGINE_NAMES: {} }));
vi.mock("@/features/spaces/agent_workspace/hub_channel", () => ({}));
vi.mock("@/features/spaces/agent_workspace/hub_api", () => ({}));
vi.mock("@/features/spaces/agent_workspace/hub_resources", () => ({}));
vi.mock("@/features/spaces/api/api", () => ({}));

afterEach(cleanup);

it("shows the newest built-in definition once, keeps separately named helpers and ignores foreign Spaces", async () => {
  const legacy = {
    agent_id: "orchestrator",
    agent_name: "Orchestrator",
    origin: "orchestrator",
    revision: 1,
    space_id: "team",
  };
  const main = { ...legacy, agent_id: "built-in", agent_name: "main", main: true };
  const named = { ...legacy, agent_id: "custom", origin: "custom" };
  list.mockResolvedValueOnce({
    agents: [
      legacy,
      main,
      named,
      { ...main, revision: 2 },
      { ...main, space_id: "other", revision: 8 },
    ],
  });
  const hook = renderHook(() => useAgentDirectory("team"));
  await waitFor(() =>
    expect(hook.result.current.agents).toEqual([{ ...main, revision: 2 }, named]),
  );
});

it("preserves the legacy Orchestrator if no main has been returned", async () => {
  const legacy = {
    agent_id: "orchestrator",
    agent_name: "Orchestrator",
    origin: "orchestrator",
    revision: 1,
    space_id: "older",
  };
  list.mockResolvedValueOnce({ agents: [legacy] });
  const hook = renderHook(() => useAgentDirectory("older"));
  await waitFor(() => expect(hook.result.current.agents).toEqual([legacy]));
});
