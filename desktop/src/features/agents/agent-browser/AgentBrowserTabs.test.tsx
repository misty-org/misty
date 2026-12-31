import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TabStrip } from "@misty-ui/desktop";
import { browserPageScope, useBrowserPages } from "./AgentBrowserTabs";
import {
  addBrowserTab,
  finishTaskViews,
  resetAgentBrowser,
  setBrowserExpanded,
  useAgentBrowser,
} from "./agentBrowserStore";

const host = vi.hoisted(() => ({ close: vi.fn(), external: vi.fn() }));
vi.mock("@/features/agents/tabs/agentTabs", () => ({
  agentTab: () => ({ busy: 0 }),
  closeAgentTab: host.close,
}));
vi.mock("@/features/browser", () => ({ SiteIcon: () => null }));
vi.mock("@/shared/platform/openExternalLink", () => ({ openSystemExternalLink: host.external }));

function Header() {
  const pages = useBrowserPages("chat")!;
  return (
    <TabStrip
      label="Agent pages"
      tabs={pages.tabs}
      active={pages.shown ?? null}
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

it("closes a finished agent's page", () => {
  finishTaskViews("one");
  render(<Header />);
  fireEvent.click(screen.getByRole("button", { name: "Close Page b" }));
  expect(host.close).toHaveBeenCalledExactlyOnceWith("b");
});

it("marks no page while the person's own tabs show, and a click on one brings it up", () => {
  setBrowserExpanded("chat", false);
  render(<Header />);
  expect(screen.queryByRole("tab", { selected: true })).toBeNull();
  fireEvent.click(screen.getByRole("tab", { name: "Page a" }));
  expect(screen.getByRole("tab", { selected: true }).textContent).toContain("Page a");
});
