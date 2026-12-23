import { afterEach, expect, it, vi } from "vitest";
import { useSidePanel } from "./context-panel/side_panel_store";
import { focusFileOpener, focusToolHost, openInWorkspace, openTool } from "./tool_host";

const release: (() => void)[] = [];
afterEach(() => {
  release.splice(0).forEach((stop) => stop());
  useSidePanel.setState({ tabs: [], panes: [], active: null, activeTabId: null, panelOpen: false });
});

it("opens a tool in the focused page's own block and leaves the side panel alone", () => {
  const show = vi.fn();
  const host = { panes: new Set(["files", "terminal"] as const), show };
  release.push(focusToolHost(host));
  openTool("files");
  expect(show).toHaveBeenCalledWith("files");
  expect(useSidePanel.getState().panes).toEqual([]);
  // A tool the page has no block for still has the side panel.
  openTool("tasks");
  expect(useSidePanel.getState().panes).toEqual(["tasks"]);
});

it("goes back to the side panel once the page loses the focus", () => {
  const show = vi.fn();
  focusToolHost({ panes: new Set(["changes"] as const), show })();
  openTool("changes");
  expect(show).not.toHaveBeenCalled();
  expect(useSidePanel.getState().panes).toEqual(["changes"]);
});

it("asks the focused workspace to open a file and reports one it can't", () => {
  expect(openInWorkspace("/repo/a.ts")).toBe(false);
  const open = vi.fn((path: string) => path.startsWith("/repo/"));
  release.push(focusFileOpener(open));
  expect(openInWorkspace("/repo/a.ts", 4)).toBe(true);
  expect(open).toHaveBeenCalledWith("/repo/a.ts", 4);
  expect(openInWorkspace("/elsewhere/a.ts")).toBe(false);
});
