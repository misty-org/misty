import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({ toggleBrowser: vi.fn(), sidePanel: false, load: vi.fn() }));
vi.mock("./ChatSidePanels", () => ({ useSidePanelShown: () => m.sidePanel }));
vi.mock("@/features/agents/tabs/agent_person_tabs", () => ({ toggleChatBrowser: m.toggleBrowser }));
vi.mock("./rail_layout_store", async () => {
  const { create } = await import("zustand");
  return {
    useRailLayout: create(() => ({
      order: [
        "new-task",
        "goal",
        "memory",
        "session",
        "steps",
        "changes",
        "files",
        "terminal",
        "browser",
      ],
      hidden: ["goal"],
      load: m.load,
      set: vi.fn(),
      reset: vi.fn(),
    })),
  };
});

import { ContextRail } from "./ContextRail";
import { useContextPanel } from "./context_panel_store";
import { useAgentBrowser } from "@/features/agents/agent-browser/agent_browser_store";

const button = (name: string) => screen.getByRole("button", { name });

beforeEach(() => {
  m.sidePanel = false;
  m.toggleBrowser.mockReset();
  m.load.mockReset().mockResolvedValue(undefined);
  useContextPanel.setState({ tab: null, session: false, expanded: false });
  useAgentBrowser.setState({ chats: {}, tabs: {} });
});
afterEach(cleanup);

describe("ContextRail", () => {
  it("lists the shown panels, starts a new task and toggles a panel", () => {
    const onNewTask = vi.fn();
    render(<ContextRail conversationId="c1" disabled={false} onNewTask={onNewTask} />);
    expect(m.load).toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Goal" })).toBeNull();
    fireEvent.click(button("New task"));
    expect(onNewTask).toHaveBeenCalled();
    fireEvent.click(button("Files"));
    expect(useContextPanel.getState().tab).toBe("files");
    expect(button("Files").getAttribute("aria-pressed")).toBe("true");
    fireEvent.click(button("Session"));
    expect(useContextPanel.getState().session).toBe(true);
  });

  it("shows the session over an open side panel instead of beside it", () => {
    m.sidePanel = true;
    useContextPanel.setState({ tab: "files" });
    render(<ContextRail conversationId="c1" disabled onNewTask={vi.fn()} />);
    expect((button("New task") as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(button("Session"));
    expect(useContextPanel.getState()).toMatchObject({ tab: null, session: true });
  });

  it("closes the agent browser to show the session when that is the side panel", () => {
    m.sidePanel = true;
    useAgentBrowser.setState({
      chats: { c1: { conversationId: "c1", views: [], shownView: "", expanded: true } },
      tabs: {},
    });
    render(<ContextRail conversationId="c1" disabled={false} onNewTask={vi.fn()} />);
    fireEvent.click(button("Session"));
    expect(useAgentBrowser.getState().chats.c1!.expanded).toBe(false);
    expect(useContextPanel.getState().session).toBe(true);
  });

  it("opens the chat's browser, or closes the panel covering it", () => {
    render(<ContextRail conversationId="c1" disabled={false} onNewTask={vi.fn()} />);
    fireEvent.click(button("Browser"));
    expect(m.toggleBrowser).toHaveBeenCalledWith("c1");
    cleanup();
    useAgentBrowser.setState({
      chats: {
        c1: { conversationId: "c1", views: [{ id: "v" } as never], shownView: "v", expanded: true },
      },
      tabs: {},
    });
    useContextPanel.setState({ tab: "terminal" });
    render(<ContextRail conversationId="c1" disabled={false} onNewTask={vi.fn()} />);
    fireEvent.click(button("Browser"));
    expect(useContextPanel.getState().tab).toBeNull();
    expect(m.toggleBrowser).toHaveBeenCalledTimes(1);
  });
});
