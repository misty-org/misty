import {
  cleanup,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import type { GlobalAiConversation } from "@/features/agents/conversations/state/conversation_types";

const mocks = vi.hoisted(() => ({
  engines: null as null | Array<{ id: string; name: string; installed: boolean }>,
  readiness: {} as Record<string, string>,
  save: vi.fn(),
  update: vi.fn(),
  remove: vi.fn(async () => undefined),
  deleteConversation: vi.fn<(id: string) => Promise<void>>(async () => undefined),
  openRoute: vi.fn(),
  openHub: vi.fn(),
  projects: vi.fn(),
}));

vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spacesGateway: { get: () => ({ spaceRequest: mocks.projects }) },
}));

vi.mock("@/features/agents/engines/engines_api", () => ({
  mistyEngine: "misty",
  useEnginesList: () => ({ data: mocks.engines ?? undefined, loading: mocks.engines === null }),
}));
vi.mock("@/features/agents/engines/engine_readiness", () => ({
  useEngineReadiness: (engine: string) => ({ view: {}, state: mocks.readiness[engine] ?? "ready" }),
  blocksAgent: (state: string) => state === "get" || state === "sign-in",
}));
vi.mock("@/features/agents/engines/EngineNextStep", () => ({
  EngineNextStep: ({ engine }: { engine: string }) => <span>{`Set up ${engine}`}</span>,
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", async () => {
  const { create } = await import("zustand");
  return {
    useMistyStore: create(() => ({
      conversations: [] as Array<{ id: string; agentId: string }>,
      deleteConversation: mocks.deleteConversation,
    })),
  };
});
vi.mock("@/features/agents/personal/personal_agents_api", () => ({
  personalAgentsAPI: { remove: mocks.remove },
}));
vi.mock("@/features/agents/personal/AgentAvatar", () => ({ AgentAvatar: () => null }));
vi.mock("@/features/agents/personal/personal_agents_store", async () => {
  const { create } = await import("zustand");
  return { usePersonalAgentsStore: create(() => ({ agents: [] as unknown[], selected: {} })) };
});
vi.mock("@/features/agents/personal/save_agent", () => ({
  saveAgent: mocks.save,
  updateAgent: mocks.update,
}));
vi.mock("./agents_hub_store", () => ({ openAgentsHub: mocks.openHub, openAgentsPage: vi.fn() }));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: mocks.openRoute }));
vi.mock("@/features/agents/threads/open_agent_thread", () => ({
  openAgentThread: (agent: string, _thread: string | undefined, open: (route: string) => void) =>
    open(`/spaces/s1/chat?conversation=${agent}`),
}));

const conversation = (id: string, agentId: string): GlobalAiConversation => ({
  id,
  agentId,
  title: id,
  createdAt: "2026-11-30T00:00:00Z",
  updatedAt: "2026-11-30T00:00:00Z",
  messages: [],
  remote: false,
});

const { useMistyStore } = await import("@/features/agents/conversations/state/use_misty_store");
const { usePersonalAgentsStore } = await import("@/features/agents/personal/personal_agents_store");
const { AgentPersonRows, NewAgentDialogOpen, useListedAgents } = await import("./AgentPeople");

function Making() {
  const [open, setOpen] = useState(true);
  return <NewAgentDialogOpen open={open} onOpenChange={setOpen} spaceId="s1" projectId="p1" />;
}

const agent = (over: Record<string, unknown>) =>
  ({
    id: "a1",
    name: "Scout",
    engine: "claude",
    enabled: true,
    ...over,
  }) as never;

const ui = (node: React.ReactNode) => render(<TooltipProvider>{node}</TooltipProvider>);

beforeEach(() => {
  mocks.projects.mockReset().mockResolvedValue({ projects: [] });
  mocks.engines = [
    { id: "codex", name: "Codex", installed: false },
    { id: "claude", name: "Claude Code", installed: true },
    { id: "misty", name: "Misty", installed: true },
  ];
  mocks.readiness = {};
  mocks.save.mockReset().mockResolvedValue({ id: "made" });
  mocks.update.mockReset().mockResolvedValue(undefined);
  mocks.remove.mockClear();
  mocks.openRoute.mockClear();
  useMistyStore.setState({ conversations: [] });
  usePersonalAgentsStore.setState({ agents: [], selected: {} });
});
afterEach(cleanup);

describe("agent people", () => {
  it("lists enabled agents the person made, filtered by name", () => {
    usePersonalAgentsStore.setState({
      agents: [
        agent({ id: "a1", name: "Scout" }),
        agent({ id: "a2", name: "Writer" }),
        agent({ id: "off", name: "Off", enabled: false }),
        agent({ id: "sys", name: "Misty", system_managed: true }),
      ],
    });
    const { result, rerender } = renderHook(({ query }) => useListedAgents(query), {
      initialProps: { query: "" },
    });
    expect(result.current.map((one: { id: string }) => one.id)).toEqual(["a1", "a2"]);
    rerender({ query: " wri " });
    expect(result.current.map((one: { id: string }) => one.id)).toEqual(["a2"]);
  });

  it("shows each agent with its engine and opens its chat", () => {
    ui(<AgentPersonRows agents={[agent({})]} />);
    expect(screen.getByText("Claude Code")).toBeTruthy();
    fireEvent.click(screen.getAllByRole("button", { name: /Scout/ })[0]!);
    expect(mocks.openRoute).toHaveBeenCalledWith("/spaces/s1/chat?conversation=a1");
  });

  it("says when an agent's engine isn't ready and offers the next step", () => {
    mocks.readiness = { claude: "sign-in", codex: "get" };
    ui(
      <AgentPersonRows agents={[agent({}), agent({ id: "a2", name: "Coder", engine: "codex" })]} />,
    );
    expect(screen.getByText("Claude Code isn't signed in")).toBeTruthy();
    expect(screen.getByText("Codex isn't installed")).toBeTruthy();
    expect(screen.getByText("Set up claude")).toBeTruthy();
  });

  it("renames an agent from its menu", async () => {
    ui(<AgentPersonRows agents={[agent({})]} />);
    fireEvent.contextMenu(screen.getByText("Scout"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Rename" }));
    const dialog = await screen.findByRole("dialog", { name: "Rename agent" });
    const field = within(dialog).getByRole("textbox");
    fireEvent.change(field, { target: { value: "Ranger" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(mocks.update).toHaveBeenCalledWith(expect.objectContaining({ id: "a1" }), {
        name: "Ranger",
      }),
    );
  });

  it("deletes an agent with its chats after asking", async () => {
    useMistyStore.setState({
      conversations: [
        conversation("c1", "a1"),
        conversation("c2", "a1"),
        conversation("c3", "other"),
      ],
    });
    usePersonalAgentsStore.setState({ agents: [agent({})], selected: { global: "a1" } });
    ui(<AgentPersonRows agents={[agent({})]} />);
    fireEvent.contextMenu(screen.getByText("Scout"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Delete" }));
    const ask = await screen.findByRole("alertdialog");
    expect(within(ask).getByText(/Scout and its 2 chats will be deleted/)).toBeTruthy();
    fireEvent.click(within(ask).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(mocks.remove).toHaveBeenCalledWith("a1"));
    expect(mocks.deleteConversation.mock.calls.map(([id]) => id)).toEqual(["c1", "c2"]);
    expect(usePersonalAgentsStore.getState()).toMatchObject({ agents: [], selected: {} });
  });

  it("offers no menu on an agent the person can't change", () => {
    ui(<AgentPersonRows agents={[agent({ can_edit: false })]} />);
    fireEvent.contextMenu(screen.getByText("Scout"));
    expect(screen.queryByRole("menuitem", { name: "Rename" })).toBeNull();
  });

  it("makes a new agent on the first installed engine with a suggested name", async () => {
    ui(<Making />);
    const dialog = await screen.findByRole("dialog", { name: "New agent" });
    expect(within(dialog).getByRole("combobox", { name: "Engine" }).textContent).toContain(
      "Claude Code",
    );
    fireEvent.click(within(dialog).getByRole("button", { name: "Create agent" }));
    await waitFor(() => expect(mocks.save).toHaveBeenCalled());
    const input = mocks.save.mock.calls[0]![0] as {
      name: string;
      engine: string;
      project_id: string;
    };
    expect(input.engine).toBe("claude");
    expect(input.project_id).toBe("p1");
    expect(input.name.length).toBeGreaterThan(0);
    expect(mocks.save.mock.calls[0]![2]).toEqual({ spaceId: "s1" });
    expect(mocks.openRoute).toHaveBeenCalledWith("/spaces/s1/chat?conversation=made");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("allows creation with no projects and no folder grants", async () => {
    ui(<NewAgentDialogOpen open onOpenChange={vi.fn()} spaceId="s1" />);
    expect(await screen.findByText("Project (optional)")).toBeTruthy();
    expect(screen.getByRole("button", { name: "New project" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Create agent" }));
    await waitFor(() => expect(mocks.save).toHaveBeenCalledOnce());
    expect(mocks.save.mock.calls[0]![0]).toMatchObject({ project_id: "", engine: "claude" });
    expect(mocks.projects).toHaveBeenCalledWith("/spaces/s1/projects");
  });

  it("leaves project access opt-in when there are existing projects", async () => {
    mocks.projects.mockResolvedValue({ projects: [{ id: "p1", name: "Misty" }] });
    ui(<NewAgentDialogOpen open onOpenChange={vi.fn()} spaceId="s1" />);
    const picker = await screen.findByRole("combobox", { name: "Project" });
    expect(picker.textContent).toContain("No project");
    fireEvent.click(screen.getByRole("button", { name: "Create agent" }));
    await waitFor(() => expect(mocks.save).toHaveBeenCalledOnce());
    expect(mocks.save.mock.calls[0]![0]).toMatchObject({ project_id: "" });
  });

  it("keeps creation disabled without a Space and blocks the Enter shortcut too", async () => {
    ui(<NewAgentDialogOpen open onOpenChange={vi.fn()} spaceId="" />);
    await screen.findByText("No Spaces yet");
    const button = screen.getByRole("button", { name: "Create agent" }) as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    fireEvent.keyDown(screen.getByRole("textbox"), { key: "Enter" });
    expect(mocks.save).not.toHaveBeenCalled();
  });

  it("names a new agent as typed, and keeps the dialog open with the error when saving fails", async () => {
    mocks.save.mockRejectedValue(new Error("Name taken"));
    ui(<Making />);
    const dialog = await screen.findByRole("dialog", { name: "New agent" });
    const name = within(dialog).getByRole("textbox");
    fireEvent.change(name, { target: { value: "  Ranger " } });
    fireEvent.keyDown(name, { key: "Enter" });
    expect(await within(dialog).findByText("Name taken")).toBeTruthy();
    expect((mocks.save.mock.calls[0]![0] as { name: string }).name).toBe("Ranger");
  });

  it("sends the person to install an engine when none is installed", async () => {
    mocks.engines = [{ id: "codex", name: "Codex", installed: false }];
    ui(<Making />);
    const dialog = await screen.findByRole("dialog", { name: "New agent" });
    expect(
      (within(dialog).getByRole("button", { name: "Create agent" }) as HTMLButtonElement).disabled,
    ).toBe(true);
    fireEvent.click(within(dialog).getByRole("button", { name: "Install an engine" }));
    expect(mocks.openHub).toHaveBeenCalledWith("clis");
  });
});
