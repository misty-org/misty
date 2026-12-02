import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({ addPersonTab: vi.fn(), closeAgentTab: vi.fn() }));
vi.mock("@/features/agents/tabs/agent_person_tabs", () => ({ addPersonTab: m.addPersonTab }));
vi.mock("@/features/agents/tabs/agent_tabs", () => ({ closeAgentTab: m.closeAgentTab }));
vi.mock("@/features/browser", () => ({
  SiteIcon: (props: { url: string; onFailed(): void }) => (
    <img alt={`icon ${props.url}`} onError={props.onFailed} />
  ),
}));

import { AgentBrowserTabs } from "./AgentBrowserTabs";
import { useAgentBrowser, type AgentBrowserView } from "./agent_browser_store";

const view = (shownScope = "s1"): AgentBrowserView => ({
  id: "v1",
  label: "Research",
  taskId: "task",
  tabs: ["s1", "s2", "s3", "s4"],
  shownScope,
  status: "working",
  lastActed: 0,
});

function seed(shownScope = "s1") {
  useAgentBrowser.setState({
    chats: {
      c1: { conversationId: "c1", views: [view(shownScope)], shownView: "v1", expanded: false },
    },
    tabs: {
      s1: { scopeId: "s1", viewId: "v1", title: "Docs", url: "https://docs.example.com" },
      s2: {
        scopeId: "s2",
        viewId: "v1",
        title: "",
        url: "https://www.github.com/x",
        loading: true,
      },
      s3: { scopeId: "s3", viewId: "v1", title: "", url: "" },
    },
  });
}

const shown = () => useAgentBrowser.getState().chats.c1!.views[0]!.shownScope;

function Tabs() {
  const current = useAgentBrowser((state) => state.chats.c1!.views[0]!);
  return <AgentBrowserTabs conversationId="c1" view={current} />;
}

beforeEach(() => {
  seed();
  m.addPersonTab.mockReset();
  m.closeAgentTab.mockReset().mockResolvedValue(undefined);
  vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
    callback(0);
    return 0;
  });
});
afterEach(cleanup);

describe("AgentBrowserTabs", () => {
  it("names each tab by its title, site, or as a new or unknown page", () => {
    render(<Tabs />);
    const tabs = screen.getAllByRole("tab");
    expect(tabs.map((tab) => tab.textContent)).toEqual(["Docs", "github.com", "New tab", "Page"]);
    expect(tabs[0]!.getAttribute("aria-selected")).toBe("true");
    expect(screen.getByRole("tablist", { name: "Research tabs" })).toBeTruthy();
    expect(screen.getByAltText("icon https://docs.example.com")).toBeTruthy();
  });

  it("falls back to the globe when a site icon fails", () => {
    render(<Tabs />);
    fireEvent.error(screen.getByAltText("icon https://docs.example.com"));
    expect(screen.queryByAltText("icon https://docs.example.com")).toBeNull();
  });

  it("shows a tab when picked and moves between tabs with the arrow keys", () => {
    render(<Tabs />);
    fireEvent.click(screen.getAllByRole("tab")[2]!);
    expect(shown()).toBe("s3");
    fireEvent.keyDown(screen.getAllByRole("tab")[2]!, { key: "ArrowRight" });
    expect(shown()).toBe("s4");
    fireEvent.keyDown(screen.getAllByRole("tab")[3]!, { key: "ArrowRight" });
    expect(shown()).toBe("s1");
    fireEvent.keyDown(screen.getAllByRole("tab")[0]!, { key: "ArrowLeft" });
    expect(shown()).toBe("s4");
    fireEvent.keyDown(screen.getAllByRole("tab")[3]!, { key: "Home" });
    expect(shown()).toBe("s1");
    fireEvent.keyDown(screen.getAllByRole("tab")[0]!, { key: "End" });
    expect(shown()).toBe("s4");
    expect(document.activeElement?.getAttribute("data-scope")).toBe("s4");
    fireEvent.keyDown(screen.getAllByRole("tab")[3]!, { key: "ArrowLeft", metaKey: true });
    fireEvent.keyDown(screen.getAllByRole("tab")[3]!, { key: "a" });
    expect(shown()).toBe("s4");
  });

  it("closes a tab from its button or a middle click", () => {
    render(<Tabs />);
    fireEvent.click(screen.getByRole("button", { name: "Close Docs" }));
    expect(m.closeAgentTab).toHaveBeenCalledWith("s1");
    fireEvent(
      screen.getAllByRole("tab")[1]!,
      new MouseEvent("auxclick", { bubbles: true, button: 1 }),
    );
    expect(m.closeAgentTab).toHaveBeenCalledWith("s2");
    fireEvent(
      screen.getAllByRole("tab")[2]!,
      new MouseEvent("auxclick", { bubbles: true, button: 2 }),
    );
    expect(m.closeAgentTab).toHaveBeenCalledTimes(2);
  });

  it("opens a new tab for the agent and shows it", () => {
    m.addPersonTab.mockReturnValueOnce("s9").mockReturnValueOnce(undefined);
    render(<Tabs />);
    fireEvent.click(screen.getByRole("button", { name: "New tab for the agent" }));
    expect(m.addPersonTab).toHaveBeenCalledWith("c1", {
      id: "v1",
      label: "Research",
      taskId: "task",
    });
    expect(shown()).toBe("s9");
    fireEvent.click(screen.getByRole("button", { name: "New tab for the agent" }));
    expect(shown()).toBe("s9");
  });
});
