import { afterEach, expect, it, vi } from "vitest";
import { useAgentBrowser } from "./agent-browser/agent_browser_store";
import { useSidePanel } from "./context-panel/side_panel_store";
import { focusFileOpener, openInWorkspace, openPersonBrowser } from "./tool_host";

const release: (() => void)[] = [];
afterEach(() => {
  release.splice(0).forEach((stop) => stop());
  useSidePanel.setState({ tabs: [], panes: [], active: null, activeTabId: null, panelOpen: false });
});

it("opens the person's own tabs, whichever agent's page was up", () => {
  const chat = { conversationId: "c", views: [], shownView: "v", expanded: true };
  useAgentBrowser.setState({ chats: { c: chat }, tabs: {} });
  openPersonBrowser();
  expect(useAgentBrowser.getState().chats.c!.expanded).toBe(false);
  expect(useSidePanel.getState().active).toBe("browser");
});

it("asks the focused workspace to open a file and reports one it can't", () => {
  expect(openInWorkspace("/repo/a.ts")).toBe(false);
  const open = vi.fn((path: string) => path.startsWith("/repo/"));
  release.push(focusFileOpener(open));
  expect(openInWorkspace("/repo/a.ts", 4)).toBe(true);
  expect(open).toHaveBeenCalledWith("/repo/a.ts", 4);
  expect(openInWorkspace("/elsewhere/a.ts")).toBe(false);
});
