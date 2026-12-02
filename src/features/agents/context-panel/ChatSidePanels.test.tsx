import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@/features/agents/memory/AgentMemoryPage", () => ({
  AgentMemoryPage: (props: { agentName: string; spaceId?: string }) => (
    <div>
      Memory of {props.agentName} in {props.spaceId ?? "none"}
    </div>
  ),
}));
vi.mock("@/features/agents/goals/SessionGoalPanel", () => ({
  SessionGoalPanel: () => <div>Goal panel</div>,
}));
vi.mock("@/features/agents/personal/agent_home_space", () => ({ homeSpaceOf: () => "space-1" }));
vi.mock("./AgentProfileCard", () => ({ AgentProfileCard: () => <div>Profile card</div> }));
vi.mock("./AgentContextPanel", () => ({
  AgentContextPanel: (props: { tab: string }) => <div>Context {props.tab}</div>,
}));
vi.mock("./SessionPanel", () => ({ SessionPanel: () => <div>Session details</div> }));
vi.mock("@/features/agents/agent-browser/AgentBrowser", () => ({
  AgentBrowser: (props: { conversationId: string }) => (
    <div>Browser for {props.conversationId}</div>
  ),
}));

import { ChatSessionCard, useAgentChatSidePanel, useSidePanelShown } from "./ChatSidePanels";
import { useContextPanel } from "./context_panel_store";
import { useAgentBrowser } from "@/features/agents/agent-browser/agent_browser_store";
import { useBrowserLog } from "@/features/agents/browser-log/browser_log_store";

const agent = { id: "a1", name: "Scout", engine: "claude" } as never;

function Panel(props: { active?: boolean; conversationId?: string }) {
  const node = useAgentChatSidePanel({
    conversationId: props.conversationId ?? "c1",
    agent,
    accountId: "acct",
    active: props.active ?? true,
  });
  const shown = useSidePanelShown(props.conversationId ?? "c1");
  return (
    <>
      <p>{shown ? "covered" : "clear"}</p>
      {node}
    </>
  );
}

const openBrowser = () =>
  useAgentBrowser.setState({
    chats: {
      c1: { conversationId: "c1", views: [{ id: "v" } as never], shownView: "v", expanded: true },
    },
    tabs: {},
  });

beforeEach(() => {
  useContextPanel.setState({ tab: null, session: false, expanded: false });
  useAgentBrowser.setState({ chats: {}, tabs: {} });
  useBrowserLog.setState({ chats: {} });
});
afterEach(cleanup);

describe("chat side panels", () => {
  it("shows nothing with no panel open or while the chat isn't active", () => {
    render(<Panel />);
    expect(screen.getByText("clear")).toBeTruthy();
    cleanup();
    useContextPanel.setState({ tab: "files" });
    render(<Panel active={false} />);
    expect(screen.queryByText("Context files")).toBeNull();
  });

  it("opens a tool's panel, widens it and closes it", async () => {
    useContextPanel.setState({ tab: "terminal" });
    render(<Panel />);
    expect(await screen.findByText("Context terminal")).toBeTruthy();
    expect(screen.getByText("covered")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Widen/ }));
    expect(useContextPanel.getState().expanded).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: /Close/ }));
    expect(useContextPanel.getState().tab).toBeNull();
  });

  it("shows the goal, the memory and the agent's profile", () => {
    useContextPanel.setState({ tab: "goal" });
    const view = render(<Panel />);
    expect(screen.getByText("Goal panel")).toBeTruthy();
    act(() => useContextPanel.setState({ tab: "memory" }));
    expect(screen.getByText("Memory of Scout in space-1")).toBeTruthy();
    act(() => useContextPanel.setState({ tab: "profile" }));
    expect(screen.getByText("Profile card")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Close/ }));
    expect(useContextPanel.getState().tab).toBeNull();
    view.unmount();
  });

  it("shows one panel at a time: the browser closes a tool, and a tool shrinks the browser", async () => {
    useContextPanel.setState({ tab: "files" });
    render(<Panel />);
    act(() => openBrowser());
    expect(useContextPanel.getState().tab).toBeNull();
    expect(await screen.findByText("Browser for c1")).toBeTruthy();
    act(() => useContextPanel.setState({ tab: "changes" }));
    expect(useAgentBrowser.getState().chats.c1!.expanded).toBe(false);
  });

  it("closes the browser and its log together", async () => {
    openBrowser();
    useBrowserLog.setState({ chats: { c1: { runId: "r", openedAt: 1 } } });
    render(<Panel />);
    expect(screen.getByText("Browser log")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Close/ }));
    expect(useBrowserLog.getState().chats.c1).toBeUndefined();
    expect(useAgentBrowser.getState().chats.c1!.expanded).toBe(false);
  });
});

describe("ChatSessionCard", () => {
  it("floats the session card unless a side panel covers it", async () => {
    const view = render(<ChatSessionCard conversationId="c1" agent={agent} />);
    expect(screen.queryByText("Session details")).toBeNull();
    act(() => useContextPanel.setState({ session: true }));
    expect(await screen.findByText("Session details")).toBeTruthy();
    act(() => useContextPanel.setState({ tab: "files" }));
    expect(screen.queryByText("Session details")).toBeNull();
    view.unmount();
  });
});
