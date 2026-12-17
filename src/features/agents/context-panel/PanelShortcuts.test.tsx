import { useRef } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { dispatchShortcutEvent, registerShortcutHandler } from "@/features/shortcuts";
import { useChatToolShortcuts } from "./ChatTools";
import { useAgentBrowser } from "@/features/agents/agent-browser/agent_browser_store";
import { ChatSidePanelHeader } from "./ChatSidePanel";
import { sidePanelShown, useSidePanel } from "./side_panel_store";

const host = vi.hoisted(() => ({ list: vi.fn(), closePage: vi.fn(), pinned: true }));
vi.mock("@/shared/shortcuts/bindings", async (original) => ({
  ...(await original<object>()),
  detectShortcutPlatform: () => "macos",
}));
vi.mock("@/features/agents/agent-browser/AgentBrowserTabs", () => ({
  browserPageScope: (id: string) => (id.startsWith("page-") ? id.slice(5) : undefined),
  useBrowserPages: () => ({
    tabs: [{ id: "page-one", label: "Docs", closeLabel: host.pinned ? undefined : "Close Docs" }],
    shown: "page-one",
    close: host.closePage,
  }),
}));
vi.mock("./terminal/terminal_api", () => ({ terminalAPI: { list: host.list } }));
vi.mock("./chat_activity_api", () => ({
  useChatChanges: () => ({ data: [] }),
  useChangeTotals: () => ({ files: 0 }),
}));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  useWorkspaceViewId: () => "work",
}));
function Frame({ tools = true }: { tools?: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  useChatToolShortcuts(ref, tools, "chat");
  const open = useSidePanel(sidePanelShown);
  return (
    <TooltipProvider>
      <div ref={ref}>
        <div data-slot="message-composer">
          <textarea aria-label="Composer" />
        </div>
        <div className="xterm">
          <textarea aria-label="Terminal" />
        </div>
        <div data-herdr-stage="">
          <textarea aria-label="Herdr" />
        </div>
        <div className="cm-editor">
          <textarea aria-label="Editor" />
        </div>
        <div data-browser-shortcuts="web">
          <textarea aria-label="Browser" />
        </div>
        {open && <ChatSidePanelHeader conversationId="chat" />}
      </div>
      <textarea aria-label="Other workspace" />
    </TooltipProvider>
  );
}
const dispatch = (event: KeyboardEvent) => dispatchShortcutEvent(event);
const focus = (name: string) => {
  const field = screen.getByLabelText(name);
  field.focus();
  return field;
};
const shortcut = (target: HTMLElement, letter: string, extra: KeyboardEventInit = {}) =>
  fireEvent.keyDown(target, {
    key: letter,
    code: "Key" + letter,
    metaKey: true,
    altKey: true,
    shiftKey: letter !== "E",
    ...extra,
  });
const panel = () => useSidePanel.getState();
beforeEach(() => {
  vi.clearAllMocks();
  host.list.mockResolvedValue([]);
  host.pinned = true;
  vi.spyOn(HTMLElement.prototype, "getClientRects").mockReturnValue([
    new DOMRect(0, 0, 10, 10),
  ] as unknown as DOMRectList);
  useSidePanel.setState({
    panes: ["files"],
    active: "files",
    activity: false,
    parked: true,
    panelOpen: false,
    widened: false,
    threadWide: undefined,
  });
  window.addEventListener("keydown", dispatch, true);
});
afterEach(() => {
  window.removeEventListener("keydown", dispatch, true);
  cleanup();
  vi.restoreAllMocks();
});
it("opens and widens a parked pane, restores it, and returns focus to the same composer when hidden", async () => {
  render(<Frame />);
  const field = focus("Composer");
  expect(shortcut(field, "E")).toBe(false);
  expect(panel()).toMatchObject({ parked: false, widened: true, active: "files" });
  const trigger = await screen.findByRole("button", { name: "Open a pane" });
  await waitFor(() => expect(document.activeElement).toBe(trigger));
  shortcut(trigger, "E");
  expect(panel().widened).toBe(false);
  shortcut(trigger, "B");
  expect(panel().parked).toBe(true);
  await waitFor(() => expect(document.activeElement).toBe(field));
  shortcut(field, "B");
  expect(panel()).toMatchObject({ parked: false, active: "files" });
});
it("opens the real plus menu and closes its active selection without touching workspace tabs", async () => {
  const workspace = vi.fn();
  const remove = registerShortcutHandler("workspace.new_tab", workspace);
  try {
    useSidePanel.setState({ parked: false, panelOpen: true });
    render(<Frame />);
    const composer = focus("Composer");
    shortcut(composer, "T");
    const menu = await screen.findByRole("menu");
    expect(host.list).toHaveBeenCalledOnce();
    shortcut(menu, "W");
    expect(panel().panes).toEqual(["files"]);
    fireEvent.click(screen.getByRole("menuitem", { name: /Changes/ }));
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    expect(panel().active).toBe("changes");
    shortcut(focus("Composer"), "W");
    expect(panel()).toMatchObject({ panes: ["files"], active: "files" });
    expect(workspace).not.toHaveBeenCalled();
  } finally {
    remove();
  }
});
it("leaves terminal sessions and pinned pages open, then closes only the unpinned browser scope", () => {
  useSidePanel.setState({
    panes: ["terminal", "browser"],
    active: "terminal",
    parked: false,
    panelOpen: true,
  });
  const { rerender } = render(<Frame />);
  const field = focus("Composer");
  expect(shortcut(field, "W")).toBe(true);
  expect(panel().panes).toEqual(["terminal", "browser"]);
  act(() => panel().select("browser"));
  expect(shortcut(field, "W")).toBe(true);
  expect(host.closePage).not.toHaveBeenCalled();
  host.pinned = false;
  rerender(<Frame />);
  expect(shortcut(field, "W")).toBe(false);
  expect(host.closePage).toHaveBeenCalledExactlyOnceWith("one");
});
it("defers while focus is outside the active chat, IME, dictation, terminal, editor, browser or an open layer owns input", () => {
  const { rerender } = render(<Frame />);
  for (const name of ["Terminal", "Herdr", "Editor", "Browser", "Other workspace"]) {
    expect(shortcut(focus(name), "B")).toBe(true);
  }
  const field = focus("Composer");
  for (const extra of [{ repeat: true }, { isComposing: true }, { keyCode: 229 }])
    expect(shortcut(field, "B", extra)).toBe(true);
  for (const attr of [
    "data-misty-dictating",
    "hidden",
    "data-tab-kept",
    "data-misty-layer-portal",
  ]) {
    field.setAttribute(attr, "");
    expect(shortcut(field, "B")).toBe(true);
    field.removeAttribute(attr);
  }
  rerender(<Frame tools={false} />);
  expect(shortcut(field, "B")).toBe(true);
  expect(panel().parked).toBe(true);
});

it("adds a blank browser tab in the right split without stealing Terminal, editor or guest input", async () => {
  useAgentBrowser.setState({ chats: {}, tabs: {} });
  render(<Frame />);
  const open = (name: string) =>
    shortcut(focus(name), "B", { ctrlKey: true, altKey: false, shiftKey: false });
  for (const name of ["Terminal", "Herdr", "Editor", "Browser", "Other workspace"]) open(name);
  expect(useAgentBrowser.getState().chats.chat).toBeUndefined();
  expect(open("Composer")).toBe(false);
  expect(panel()).toMatchObject({
    panelOpen: true,
    active: "browser",
    widened: false,
    panes: ["files", "browser"],
  });
  const active = () => useAgentBrowser.getState().chats.chat!.views[0]!;
  expect(active().tabs).toHaveLength(1);
  fireEvent.pointerDown(screen.getByRole("button", { name: "Open a pane" }), {
    button: 0,
    pointerType: "mouse",
  });
  fireEvent.click(await screen.findByRole("menuitem", { name: /New browser tab in right split/ }));
  expect(active().tabs).toHaveLength(2);
  useAgentBrowser.setState({ chats: {}, tabs: {} });
});
