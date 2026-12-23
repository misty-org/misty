import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TabStrip } from "@misty/ui";
import { browserPageScope, useBrowserPages } from "./AgentBrowserTabs";
import {
  addBrowserTab,
  finishTaskViews,
  resetAgentBrowser,
  setBrowserExpanded,
  useAgentBrowser,
} from "./agent_browser_store";

const host = vi.hoisted(() => ({ close: vi.fn(), empty: vi.fn(), external: vi.fn() }));
vi.mock("@/features/agents/tabs/agent_tabs", () => ({
  agentTab: () => ({ busy: 0 }),
  closeAgentTab: host.close,
}));
vi.mock("@/features/browser", () => ({ SiteIcon: () => null }));
vi.mock("@/shared/platform/open_external_link", () => ({ openSystemExternalLink: host.external }));

function Header() {
  const pages = useBrowserPages("chat", host.empty)!;
  return (
    <TabStrip
      label="Agent pages"
      tabs={pages.tabs}
      active={pages.shown}
      onSelect={(id) => pages.show(browserPageScope(id)!)}
      onClose={(id) => void pages.close(browserPageScope(id)!)}
    />
  );
}
const add = (id: string) =>
  addBrowserTab(
    "chat",
    { id: "main", taskId: "one", label: "Main" },
    { scopeId: id, url: `https://example.test/${id}`, title: `Page ${id}`, viewId: `page-${id}` },
  );

beforeEach(() => {
  vi.clearAllMocks();
  host.external.mockResolvedValue(undefined);
  resetAgentBrowser();
  add("a");
  add("b");
  setBrowserExpanded("chat", true);
});
afterEach(cleanup);

it("shows each page the agent opened, and closes none while it works", () => {
  render(<Header />);
  fireEvent.click(screen.getByRole("tab", { name: "Page a" }));
  expect(useAgentBrowser.getState().chats.chat!.views[0]!.shownScope).toBe("a");
  fireEvent.click(screen.getByRole("button", { name: "Close Page a" }));
  expect(host.close).not.toHaveBeenCalled();
});

it("closes a finished agent's page and says when the last one goes", () => {
  finishTaskViews("one");
  const { unmount } = render(<Header />);
  fireEvent.click(screen.getByRole("button", { name: "Close Page b" }));
  expect(host.close).toHaveBeenCalledExactlyOnceWith("b");
  expect(host.empty).not.toHaveBeenCalled();
  unmount();
  resetAgentBrowser();
  add("a");
  finishTaskViews("one");
  setBrowserExpanded("chat", true);
  render(<Header />);
  fireEvent.click(screen.getByRole("button", { name: "Close Page a" }));
  expect(host.empty).toHaveBeenCalledOnce();
});
