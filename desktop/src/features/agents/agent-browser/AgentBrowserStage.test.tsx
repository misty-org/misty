import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  invoke: vi.fn(),
  presented: {} as Record<string, boolean>,
  loadRunEntry: vi.fn(),
  wake: vi.fn(),
  setShown: vi.fn(),
  onScreen: true,
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: m.invoke }));
vi.mock("@features/browser", () => ({ usePresentedPageHost: () => undefined }));
vi.mock("@app/windows", () => ({
  useBrowserRuntimeStore: (select: (s: { presented: Record<string, boolean> }) => unknown) =>
    select({ presented: m.presented }),
}));
vi.mock("@features/agents/tools/runContexts", () => ({ loadRunEntry: m.loadRunEntry }));
vi.mock("@features/agents/tabs/agentTabs", () => ({
  setShownAgentTab: m.setShown,
  wakeAgentTab: m.wake,
}));
vi.mock("@shared/lib/useOnScreen", () => ({ useOnScreen: () => m.onScreen }));
vi.mock("./useAgentPageGeometry", () => ({
  agentPageKey: (id: string) => `agent-page:${id}`,
  useAgentPageGeometry: () => undefined,
}));

import { AgentBrowserStage } from "./AgentBrowserStage";
import { useAgentBrowser, usePagesLookedAt } from "./agentBrowserStore";

const seedTab = (viewId: string, url = "https://a.test") =>
  useAgentBrowser.setState({ chats: {}, tabs: { s1: { scopeId: "s1", viewId, title: "", url } } });

beforeEach(() => {
  m.invoke.mockReset().mockResolvedValue(undefined);
  m.presented = {};
  m.onScreen = true;
  m.loadRunEntry.mockReset().mockResolvedValue({ agentId: "agent-7" });
  m.wake.mockReset().mockResolvedValue(true);
  m.setShown.mockReset();
});
afterEach(cleanup);

describe("AgentBrowserStage", () => {
  it("wakes the tab and locks the page for the agent at work", async () => {
    seedTab("page-1");
    const view = render(<AgentBrowserStage scopeId="s1" locked runId="run-1" />);
    expect(m.setShown).toHaveBeenCalledWith("s1");
    expect(m.wake).toHaveBeenCalledWith("s1", expect.any(HTMLElement));
    await vi.waitFor(() =>
      expect(m.invoke).toHaveBeenCalledWith("browser_agent_set_locked", {
        request: { id: "page-1" },
        locked: true,
        ring: true,
        agent: "agent-7",
      }),
    );
    view.unmount();
    expect(m.setShown).toHaveBeenLastCalledWith(undefined);
  });

  it("counts as looked at only while it is on screen", () => {
    seedTab("page-1");
    const view = render(<AgentBrowserStage scopeId="s1" locked={false} />);
    expect(usePagesLookedAt.getState().scopes).toEqual(["s1"]);
    m.onScreen = false;
    view.rerender(<AgentBrowserStage scopeId="s1" locked={false} />);
    expect(usePagesLookedAt.getState().scopes).toEqual([]);
  });

  it("says the page is closed when it can't be woken, and when waking fails", async () => {
    useAgentBrowser.setState({ chats: {}, tabs: {} });
    m.wake.mockResolvedValueOnce(false);
    render(<AgentBrowserStage scopeId="s1" locked={false} />);
    expect(await screen.findByText("This page is closed.")).toBeTruthy();
    cleanup();
    m.wake.mockRejectedValueOnce(new Error("x"));
    render(<AgentBrowserStage scopeId="s2" locked={false} />);
    expect(await screen.findByText("This page is closed.")).toBeTruthy();
  });

  it("shows the view's picture, hiding a stale one after switching tabs, until the page is presented", () => {
    useAgentBrowser.setState({
      chats: {},
      tabs: {
        s1: { scopeId: "s1", viewId: "page-1", title: "", url: "https://a.test" },
        s2: { scopeId: "s2", viewId: "page-1", title: "", url: "https://b.test" },
      },
    });
    const view = render(<AgentBrowserStage scopeId="s1" locked={false} picture="old.png" />);
    expect(screen.getByRole("img").getAttribute("src")).toBe("old.png");
    view.rerender(<AgentBrowserStage scopeId="s2" locked={false} picture="old.png" />);
    expect(screen.queryByRole("img")).toBeNull();
    view.rerender(<AgentBrowserStage scopeId="s2" locked={false} picture="new.png" />);
    expect(screen.getByRole("img", { name: "The page's last picture" }).getAttribute("src")).toBe(
      "new.png",
    );
    m.presented = { "agent-page:page-1": true };
    view.rerender(<AgentBrowserStage scopeId="s2" locked={false} picture="new.png" />);
    expect(screen.queryByRole("img")).toBeNull();
  });

  it("offers to try again while the browser gets ready", async () => {
    useAgentBrowser.setState({ chats: {}, tabs: {} });
    m.wake.mockReturnValue(new Promise(() => undefined));
    vi.useFakeTimers();
    render(<AgentBrowserStage scopeId="s1" locked={false} />);
    await act(async () => vi.advanceTimersByTimeAsync(21_000));
    vi.useRealTimers();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(m.wake).toHaveBeenCalledTimes(2);
  });
});
