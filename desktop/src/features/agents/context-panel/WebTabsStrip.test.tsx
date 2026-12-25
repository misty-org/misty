import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import {
  addTab,
  groupTab,
  openBrowserFor,
  updateGroup,
  useBrowserTabs,
} from "@/features/browser/place/browser_tabs";
import { useBrowserSearch } from "@/features/browser/place/browser_actions";
import {
  addBrowserTab,
  resetAgentBrowser,
  setBrowserExpanded,
} from "@/features/agents/agent-browser/agent_browser_store";
import { moveWebTab } from "@/features/browser/WebTabs";
import { ChatSidePanelHeader } from "./ChatSidePanel";
import { useSidePanel } from "./side_panel_store";

vi.mock("@/shared/platform/os", async (original) => ({
  ...(await original<object>()),
  browserAvailable: () => true,
}));
vi.mock("./terminal/terminal_api", () => ({ terminalAPI: { list: async () => [] } }));
vi.mock("./chat_activity_api", () => ({
  useChatChanges: () => ({ data: [] }),
  useChangeTotals: () => ({ files: 0 }),
}));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  useWorkspaceViewId: () => "work",
}));

const show = () =>
  render(
    <TooltipProvider>
      <ChatSidePanelHeader conversationId="chat" />
    </TooltipProvider>,
  );
const names = () => screen.getAllByRole("tab").map((tab) => tab.getAttribute("aria-label"));
const web = () => useBrowserTabs.getState();

beforeEach(() => {
  resetAgentBrowser();
  useBrowserSearch.setState({ request: null });
  openBrowserFor(JSON.stringify([crypto.randomUUID(), "default", "w1"]));
  useSidePanel.setState({
    tabs: [],
    activeTabId: null,
    panes: ["files", "browser"],
    active: "browser",
    panelOpen: true,
    parked: false,
  });
});
afterEach(cleanup);

it("gives each web page its own tab beside the other panes", () => {
  addTab("https://a.test/", { title: "Alpha" });
  addTab("https://b.test/", { title: "Beta", private: true });
  show();
  expect(names()).toEqual(["Files", "Alpha", "Beta, private"]);
  expect(screen.getByRole("tab", { selected: true }).textContent).toContain("Beta");
  fireEvent.click(screen.getByRole("tab", { name: "Files" }));
  expect(useSidePanel.getState().active).toBe("files");
  fireEvent.click(screen.getByRole("tab", { name: "Alpha" }));
  expect(useSidePanel.getState().active).toBe("browser");
  expect(screen.getByRole("tab", { selected: true }).textContent).toContain("Alpha");
});

it("closes a page from its tab, and the browser with the last one", () => {
  addTab("https://a.test/", { title: "Alpha" });
  addTab("https://b.test/", { title: "Beta" });
  show();
  fireEvent.click(screen.getByRole("button", { name: "Close Beta" }));
  expect(names()).toEqual(["Files", "Alpha"]);
  fireEvent.click(screen.getByRole("button", { name: "Close Alpha" }));
  expect(names()).toEqual(["Files"]);
  expect(web().closed).toHaveLength(2);
});

it("hides the browser with its tabs still open", async () => {
  addTab("https://a.test/", { title: "Alpha" });
  show();
  fireEvent.contextMenu(screen.getByRole("tab", { name: "Alpha" }));
  const menu = await screen.findByRole("menu");
  for (const name of ["Reload", "Duplicate", "Mute", "Rename", "Add to favorites", "Close"])
    expect(within(menu).getByText(name), name).toBeTruthy();
  fireEvent.click(within(menu).getByText("Hide browser tabs"));
  await waitFor(() => expect(names()).toEqual(["Files"]));
  expect(web().tabs).toHaveLength(1);
});

it("folds a group from its chip and edits it from the chip's menu", async () => {
  const id = addTab("https://a.test/", { title: "Alpha" });
  updateGroup(groupTab(id, "new")!, { title: "Trip" });
  show();
  fireEvent.click(screen.getByRole("button", { name: "Trip" }));
  expect(names()).toEqual(["Files"]);
  fireEvent.contextMenu(screen.getByRole("button", { name: "Trip, folded" }));
  fireEvent.click(await screen.findByText("Edit group"));
  fireEvent.change(await screen.findByRole("textbox", { name: "Group name" }), {
    target: { value: "Japan" },
  });
  expect(web().groups[0]!.title).toBe("Japan");
});

it("keeps agents' pages after the person's tabs, one selected at a time", () => {
  addTab("https://a.test/", { title: "Alpha" });
  addBrowserTab(
    "chat",
    { id: "main", taskId: "one", label: "Main" },
    { scopeId: "p", url: "https://p.test/", title: "Agent page", viewId: "v" },
  );
  show();
  expect(names()).toEqual(["Files", "Alpha", "Agent page"]);
  act(() => setBrowserExpanded("chat", true));
  expect(screen.getByRole("tab", { selected: true }).textContent).toContain("Agent page");
  fireEvent.click(screen.getByRole("tab", { name: "Alpha" }));
  expect(screen.getByRole("tab", { selected: true }).textContent).toContain("Alpha");
});

it("opens another tab when Browser is picked again", async () => {
  addTab("https://a.test/", { title: "Alpha" });
  show();
  fireEvent.pointerDown(screen.getByRole("button", { name: "Open a pane" }), { button: 0 });
  fireEvent.click(await screen.findByRole("menuitem", { name: /Browser/ }));
  expect(useBrowserSearch.getState().request).toEqual({ group: undefined });
});

it("moves a tab among the web tabs and into the group it lands in", () => {
  const [a, b, c] = ["a", "b", "c"].map((name) => addTab(`https://${name}.test/`));
  const order = () => web().tabs.map((tab) => tab.id);
  expect(moveWebTab(a!, ["files", b!, a!, c!], null)).toBe(true);
  expect(order()).toEqual([b, a, c]);
  expect(moveWebTab(a!, [b!, "files", a!, c!], null)).toBe(false);
  const group = groupTab(b!, "new")!;
  expect(moveWebTab(c!, [b!, c!, a!], group)).toBe(true);
  expect(web().tabs.map((tab) => tab.group)).toEqual([group, group, undefined]);
  expect(moveWebTab(a!, [b!, a!, c!])).toBe(true);
  expect(web().tabs.find((tab) => tab.id === a)!.group).toBe(group);
});
