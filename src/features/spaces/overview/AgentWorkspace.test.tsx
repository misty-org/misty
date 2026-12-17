import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { AgentWorkspace } from "./AgentWorkspace";
import SpaceAssistant from "./SpaceAssistant";

vi.mock("@/features/agents", () => ({
  AgentAvatar: () => null,
  agentThreadPath: (space: string, channel: string, id: string) => [space, channel, id].join("/"),
  usePersonalAgentsStore: () => [],
  fromSpace: (agent: unknown) => agent,
}));
vi.mock("@/features/spaces/agent_workspace/hub_resources", () => ({
  useSpaceHub: () => ({ data: { conversation_id: "main-channel", skills: [] } }),
}));
vi.mock("@/features/spaces/agent_workspace/hub_channel", () => ({ syncHubAgent: vi.fn() }));
vi.mock("@/features/spaces/chat/SpaceChatEntry", () => ({
  SpaceChatEntry: ({ assistantChannel }: { assistantChannel: string }) => (
    <div>{assistantChannel}</div>
  ),
}));
vi.mock("./agent_directory", () => ({
  useAgentDirectory: (spaceId?: string) => ({
    agents: ["Iris", "Nova"].map((agent_name, i) => ({
      agent_name,
      agent_id: String(i),
      revision: 1,
      engine_id: "claude",
      instructions: agent_name + " instructions",
      can_run: true,
      ...(spaceId
        ? {
            space_id: spaceId,
            owner_name: "Ana",
            description: "Design",
            engine_model: "",
            visibility: "public",
            can_edit: true,
          }
        : {}),
    })),
  }),
  engineLabel: (id: string) => (id === "agy" ? "Antigravity" : "Claude Code"),
  draftOf: (agent?: { agent_name: string; instructions: string }) => ({
    name: agent?.agent_name ?? "",
    instructions: agent?.instructions ?? "",
    engine_id: "claude",
    skills: [],
    mcp_servers: [],
    connectors: [],
  }),
}));
if (!HTMLElement.prototype.scrollIntoView) {
  HTMLElement.prototype.scrollIntoView = () => undefined;
}
afterEach(cleanup);
it("keeps the agent list beside the selected configuration and excludes threads", () => {
  render(
    <TooltipProvider>
      <AgentWorkspace />
    </TooltipProvider>,
  );
  expect(screen.getByRole("region", { name: "Configuration" })).toBeTruthy();
  expect(screen.queryByText("Threads")).toBeNull();
  fireEvent.click(screen.getByText("Nova"));
  fireEvent.click(screen.getByText("Instructions"));
  expect(screen.getByDisplayValue("Nova instructions")).toBeTruthy();
  expect(screen.getByText("Iris")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Close configuration" }));
  expect(screen.queryByRole("region", { name: "Configuration" })).toBeNull();
  expect(screen.getByRole("searchbox")).toBeTruthy();
});
it("shows the same right column for Space agents and keeps channel activity out", () => {
  render(
    <TooltipProvider>
      <AgentWorkspace spaceId="team" />
    </TooltipProvider>,
  );
  const panel = screen.getByRole("region", { name: "Configuration" });
  expect(panel.closest('[data-slot="framed-page-column"]')).toBeTruthy();
  expect(screen.getByRole("searchbox").closest('[data-slot="framed-page-work"]')).toBeTruthy();
  for (const label of ["Engine", "Model", "Device", "Access", "Skills", "Tools", "Connectors"]) {
    expect(within(panel).getByText(label)).toBeTruthy();
  }
  expect(screen.queryByRole("tab")).toBeNull();
  expect(screen.queryByText("Channels")).toBeNull();
});
it("opens the Space's existing Orchestrator conversation", () => {
  render(<SpaceAssistant spaceId="s" spaceName="Team" />);
  expect(screen.getByText("main-channel")).toBeTruthy();
});

it("keeps the new agent in the directory while editing its configuration", () => {
  render(
    <TooltipProvider>
      <AgentWorkspace />
    </TooltipProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: "New" }));
  const panel = screen.getByRole("region", { name: "Configuration" });
  fireEvent.change(within(panel).getByLabelText("Name"), { target: { value: "Atlas" } });
  const draft = screen.getByRole("button", { name: /Atlas/ });
  expect(draft.closest('[data-slot="framed-page-work"]')).toBeTruthy();
  expect(draft.querySelector('[data-mark="claude-color"]')).toBeTruthy();
  fireEvent.click(within(panel).getByText("Instructions"));
  fireEvent.change(within(panel).getByLabelText("Instructions"), {
    target: { value: "Be concise." },
  });
  fireEvent.click(within(panel).getByRole("button", { name: "Done" }));
  expect(within(panel).getByDisplayValue("Atlas")).toBeTruthy();
  expect(within(panel).getByRole("button", { name: "Create" })).toBeTruthy();
});

it("previews the selected engine in both columns and restores it on cancel", async () => {
  render(
    <TooltipProvider>
      <AgentWorkspace spaceId="team" />
    </TooltipProvider>,
  );
  const panel = screen.getByRole("region", { name: "Configuration" });
  const row = screen.getByRole("button", { name: /Iris/ });
  const picker = within(panel).getByRole("combobox", { name: "Engine" });
  fireEvent.keyDown(picker, { key: "Enter" });
  fireEvent.keyDown(await screen.findByRole("option", { name: "Antigravity" }), { key: "Enter" });
  expect(within(row).getByText("Antigravity")).toBeTruthy();
  expect(row.querySelector('[data-mark="agy"]')).toBeTruthy();
  expect(picker.querySelector('[data-mark="agy"]')).toBeTruthy();
  fireEvent.click(within(panel).getByRole("button", { name: "Cancel" }));
  expect(within(row).getByText("Claude Code")).toBeTruthy();
  expect(row.querySelector('[data-mark="claude-color"]')).toBeTruthy();
});
