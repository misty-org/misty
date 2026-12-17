import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
function openMore() {
  fireEvent.pointerDown(screen.getByRole("button", { name: "More browser actions" }), {
    button: 0,
    ctrlKey: false,
    pointerType: "mouse",
  });
}
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  invoke: vi.fn(),
  pause: vi.fn(),
  resume: vi.fn(),
  navigate: vi.fn(),
  openBrowser: vi.fn(),
  add: vi.fn(),
  close: vi.fn(),
  space: "first",
  settings: {} as Record<string, unknown>,
  openSettings: vi.fn(),
  tabs: new Map<string, { runId?: string; byPerson?: boolean; viewId?: string }>(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: m.invoke }));
vi.mock("@/native/invoke", () => ({ invoke: m.invoke }));
vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: { pauseInvocation: m.pause, resumeInvocation: m.resume },
}));
vi.mock("@/features/browser", async () => ({ ...(await import("@/features/browser/webviews/BrowserNavigationButtons")), browserProfileScope: () => "scope", isValidDataStoreIdentifier: () => false, useBrowserProfiles: () => [] }));
vi.mock("@/shared/platform/desktop_os", () => ({ desktopOs: () => "macos" }));
vi.mock("./AgentBrowserStage", () => ({
  AgentBrowserStage: (props: { locked: boolean; newTab?: React.ReactNode }) => (
    <>
      <div>Stage {props.locked ? "locked" : "open"}</div>
      {props.newTab}
    </>
  ),
}));
vi.mock("./AgentBrowserTabs", () => ({ newBrowserPage: m.add }));
vi.mock("@/features/settings", () => ({
  openSettings: m.openSettings,
  settingsBoolean: () => true,
  useSettingsStore: Object.assign(
    (read: (state: unknown) => unknown) => read({ settings: { document: m.settings } }),
    { getState: () => ({ shortcuts: null }) },
  ),
}));
vi.mock("@/features/agents/personal/agent_account", () => ({ useAgentAccountId: () => "alice" }));
vi.mock("@/features/app-windows", () => ({
  useProfileWindowStore: () => ({ profile: { id: "personal", name: "Personal" }, windowId: "one" }),
  useSpaceWindowStore: () => m.space,
}));
vi.mock("./AgentViewSwitcher", () => ({ AgentViewSwitcher: () => <div>Views</div> }));
vi.mock("@/features/agents/tabs/agent_person_tabs", () => ({
  navigateShownTab: m.navigate,
  openChatBrowser: m.openBrowser,
}));
vi.mock("@/features/agents/tabs/agent_tabs", () => ({
  agentTab: (scope: string) => m.tabs.get(scope),
  closeAgentTab: m.close,
}));
vi.mock("@/features/agents/browser-log/BrowserLog", () => ({
  BrowserLog: (props: { runId: string }) => <div>Log of {props.runId}</div>,
}));

import { detectShortcutPlatform, dispatchShortcutEvent } from "@/features/shortcuts";
import { recentPage } from "./use_browser_recents";
import { NoticeViewport } from "@misty/ui";
import { AgentBrowser } from "./AgentBrowser";
import { updateBrowserTab, useAgentBrowser } from "./agent_browser_store";
import { useBrowserLog } from "@/features/agents/browser-log/browser_log_store";

function seed(
  status: "working" | "done" = "working",
  url = "https://www.example.com/a",
  extra = {},
) {
  useAgentBrowser.setState({
    chats: {
      c1: {
        conversationId: "c1",
        expanded: true,
        shownView: "v1",
        views: [
          {
            id: "v1",
            label: "Research",
            taskId: "t",
            tabs: ["s1"],
            shownScope: "s1",
            status,
            lastActed: 0,
          },
        ],
        ...extra,
      },
    },
    tabs: { s1: { scopeId: "s1", viewId: "page-1", title: "", url } },
  });
}

const view = () =>
  render(
    <>
      <AgentBrowser conversationId="c1" />
      <NoticeViewport />
    </>,
  );

beforeEach(() => {
  m.tabs.clear();
  m.space = "first";
  m.add.mockClear();
  m.close.mockClear();
  m.tabs.set("s1", { runId: "run-1" });
  m.invoke.mockReset().mockResolvedValue(undefined);
  m.pause.mockReset().mockResolvedValue(true);
  m.resume.mockReset().mockResolvedValue(true);
  m.navigate.mockReset();
  m.openBrowser.mockReset();
  m.openSettings.mockReset();
  m.settings = {};
  useBrowserLog.setState({ chats: {} });
  seed();
  vi.spyOn(window, "requestAnimationFrame").mockImplementation(() => 0);
});
afterEach(cleanup);

describe("AgentBrowser", () => {
  it("shows an empty state with New tab for a chat without an open browser", () => {
    const empty = "No tabs open";
    const { container } = render(<AgentBrowser conversationId="none" />);
    expect(container.textContent).toContain(empty);
    seed("working", "", { hidden: true });
    expect(render(<AgentBrowser conversationId="c1" />).container.textContent).toContain(empty);
  });

  it("locks the page while the agent works, and lets the person take over and hand it back", async () => {
    view();
    expect(screen.getByText("Stage locked")).toBeTruthy();
    expect((screen.getByLabelText("Page address") as HTMLInputElement).disabled).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Take over" }));
    expect(await screen.findByText("Stage open")).toBeTruthy();
    expect(m.pause).toHaveBeenCalledWith("run-1");
    fireEvent.click(screen.getByRole("button", { name: "Resume" }));
    expect(await screen.findByText("Stage locked")).toBeTruthy();
    expect(m.resume).toHaveBeenCalledWith("run-1");
  });

  it("says when the page can't be taken over or handed back", async () => {
    m.pause.mockResolvedValueOnce(false);
    view();
    fireEvent.click(screen.getByRole("button", { name: "Take over" }));
    expect(await screen.findByText("Couldn't take over the page. Try again.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Take over" }));
    await screen.findByText("Stage open");
    m.resume.mockRejectedValueOnce(new Error("gone"));
    fireEvent.click(screen.getByRole("button", { name: "Resume" }));
    expect(await screen.findByText(/Couldn't hand the page back/)).toBeTruthy();
  });

  it("drives the page once the agent is done: travel, stop, reload and go to an address", () => {
    seed("done");
    view();
    for (const [name, command] of [
      ["Back", "browser_webview_back"],
      ["Forward", "browser_webview_forward"],
      ["Stop loading", "browser_webview_stop"],
      ["Reload", "browser_webview_reload"],
    ] as const) {
      act(() => updateBrowserTab("s1", { loading: name === "Stop loading" }));
      fireEvent.click(screen.getByRole("button", { name }));
      expect(m.invoke).toHaveBeenCalledWith(command, { request: { id: "page-1" } });
    }
    const field = screen.getByLabelText("Page address") as HTMLInputElement;
    expect(field.value).toBe("example.com");
    fireEvent.focus(field);
    expect(field.value).toBe("https://www.example.com/a");
    fireEvent.change(field, { target: { value: "https://misty.dev/docs" } });
    fireEvent.keyDown(field, { key: "Enter" });
    expect(m.navigate).toHaveBeenCalledWith("s1", "https://misty.dev/docs");
    fireEvent.focus(field);
    fireEvent.change(field, { target: { value: "   " } });
    fireEvent.keyDown(field, { key: "Enter" });
    fireEvent.keyDown(field, { key: "Escape" });
    expect(m.navigate).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("button", { name: "Take over" })).toBeNull();
  });

  it("opens the browser log and goes back to the page", () => {
    view();
    openMore();
    fireEvent.click(screen.getByRole("menuitem", { name: "Browser log" }));
    expect(screen.getByText("Log of run-1")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Back to the page" }));
    expect(screen.getByText("Stage locked")).toBeTruthy();
  });

  it("shrinks into a picture", () => {
    view();
    openMore();
    fireEvent.click(screen.getByRole("menuitem", { name: "Shrink to a picture" }));
    expect(useAgentBrowser.getState().chats.c1!.detached).toBe(true);
  });

  it("focuses the address of a blank tab the person opened", () => {
    m.tabs.set("s1", { byPerson: true });
    seed("done", "");
    view();
    expect(document.activeElement).toBe(screen.getByLabelText("Page address"));
  });
});

function forwarded(key: string, id = "page-1", shiftKey = false) {
  const mac = detectShortcutPlatform() === "macos";
  const event = new KeyboardEvent("keydown", {
    key,
    code: "Key" + key.toUpperCase(),
    metaKey: mac,
    shiftKey,
    ctrlKey: !mac,
    cancelable: true,
  });
  act(() => {
    dispatchShortcutEvent(event, true, id);
  });
  return event.defaultPrevented;
}

it("allows origin reload only on the current person-owned tab", () => {
  m.tabs.set("s1", { byPerson: true, viewId: "page-1" });
  view();
  forwarded("r", "page-1", true);
  expect(m.invoke).not.toHaveBeenCalled();
  act(() => seed("done"));
  expect(forwarded("r", "page-2", true)).toBe(false);
  expect(forwarded("r", "page-1", true)).toBe(true);
  expect(m.invoke).toHaveBeenCalledExactlyOnceWith("browser_webview_reload", {
    request: { id: "page-1", scopeId: "s1", bypassCache: true },
  });
  m.tabs.set("s1", { byPerson: true, viewId: "page-2" });
  forwarded("r", "page-1", true);
  expect(m.invoke).toHaveBeenCalledOnce();
});

it("targets only the visible native page and never closes an agent tab or alters a locked page", () => {
  view();
  forwarded("r");
  forwarded("t");
  expect(m.invoke).not.toHaveBeenCalled();
  expect(m.add).not.toHaveBeenCalled();
  act(() => seed("done"));
  expect(forwarded("r", "other")).toBe(false);
  expect(m.invoke).not.toHaveBeenCalled();
  expect(forwarded("r")).toBe(true);
  expect(m.invoke).toHaveBeenCalledWith("browser_webview_reload", { request: { id: "page-1" } });
  forwarded("t");
  expect(m.add).toHaveBeenCalledOnce();
  forwarded("w");
  expect(m.close).not.toHaveBeenCalled();
  m.tabs.set("s1", { byPerson: true });
  forwarded("w");
  expect(m.close).toHaveBeenCalledWith("s1");
  const pane = screen.getByRole("region", { name: "Browser" });
  pane.hidden = true;
  expect(forwarded("t")).toBe(false);
  expect(m.add).toHaveBeenCalledOnce();
});

it("focuses the current address, opens Alt+Enter in the same view and keeps history in one Space", () => {
  seed("done", "https://old.test/doc");
  view();
  act(() => seed("done", "https://new.test:4443/doc"));
  const field = screen.getByLabelText("Page address") as HTMLInputElement;
  expect(field.value).toBe("new.test:4443");
  expect(forwarded("l")).toBe(true);
  expect(document.activeElement).toBe(field);
  expect(field.value).toBe("https://new.test:4443/doc");
  fireEvent.change(field, { target: { value: "localhost:4000" } });
  fireEvent.keyDown(field, { key: "Enter", altKey: true });
  expect(m.add).toHaveBeenCalledWith(
    "c1",
    expect.objectContaining({ id: "v1" }),
    "http://localhost:4000/",
  );
  expect(m.navigate).not.toHaveBeenCalled();
  const history = detectShortcutPlatform() === "macos" ? "y" : "h";
  expect(forwarded(history)).toBe(true);
  expect(screen.getAllByRole("option")).toHaveLength(2);
  m.space = "second";
  act(() => seed("done", "https://second.test/"));
  expect(forwarded(history)).toBe(true);
  expect(screen.getAllByRole("option")).toHaveLength(1);
  expect(screen.queryByText("https://old.test/doc")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Clear list" }));
  act(() => seed("done", "https://second.test/"));
  expect(screen.queryByRole("option")).toBeNull();
});

it("keeps each active view’s history available when switching views in one chat", () => {
  seed("done", "https://old.test/doc");
  view();
  act(() => seed("done", "https://current.test/doc"));
  const state = useAgentBrowser.getState();
  const primary = state.chats.c1!;
  const other = { ...primary.views[0]!, id: "second", tabs: ["s2"], shownScope: "s2" };
  const pick = (shownView: string) =>
    act(() => {
      useAgentBrowser.setState({
        chats: { c1: { ...primary, views: [...primary.views, other], shownView } },
        tabs: {
          ...state.tabs,
          s2: { scopeId: "s2", viewId: "page-2", title: "Other", url: "https://other.test/" },
        },
      });
    });
  const history = detectShortcutPlatform() === "macos" ? "y" : "h";
  pick("second");
  expect(forwarded(history, "page-1")).toBe(false);
  expect(forwarded(history, "page-2")).toBe(true);
  expect(screen.getAllByRole("option")).toHaveLength(1);
  pick("v1");
  expect(forwarded(history, "page-1")).toBe(true);
  expect(screen.getAllByRole("option")).toHaveLength(2);
  expect(screen.queryByText("https://other.test/")).toBeNull();
});

it("omits credentials, non-web addresses and sign-in callbacks from recents", () => {
  for (const address of [
    "file:///private/notes",
    "https://x:pass@example.org",
    "https://site.test/?code=value",
    "https://site.test/#access_token=test",
    "https://site.test/?%74oken=secret",
    "https://site.test/#/auth?ApiKey=private",
  ]) {
    expect(recentPage(address)).toBeUndefined();
  }
});

it("keeps a pinned browser page when the webview forwards the close-tab shortcut", () => {
  m.tabs.set("s1", { byPerson: true });
  seed("done");
  useAgentBrowser.setState(({ tabs }) => ({ tabs: { s1: { ...tabs.s1!, pinned: true } } }));
  view();
  expect(forwarded("w")).toBe(true);
  expect(m.close).not.toHaveBeenCalled();
});

it("starts an opted-in new tab on recent sites, supports removal and undo and isolates Spaces", async () => {
  m.settings = { general: { browser_suggest_sites: true } };
  m.tabs.set("s1", { byPerson: true });
  seed("done", "https://example.test/help");
  view();
  act(() => seed("done", "https://second.test/path?q=private"));
  act(() => seed("done", "http://localhost:9000/private"));
  act(() => seed("done", ""));
  const remove = await screen.findByRole("button", { name: "Remove example.test from history" });
  expect(screen.queryByText("second.test")).toBeNull();
  expect(screen.queryByText("localhost:9000")).toBeNull();
  expect(m.navigate).not.toHaveBeenCalled();
  fireEvent.click(remove);
  expect(screen.queryByRole("list", { name: "Suggested sites" })).toBeNull();
  fireEvent.click(screen.getByText("Undo removal"));
  fireEvent.click(screen.getByTitle("https://example.test/help"));
  expect(m.navigate).toHaveBeenCalledWith("s1", "https://example.test/help");
  m.space = "other";
  act(() => seed("done", ""));
  expect(screen.queryByRole("list", { name: "Suggested sites" })).toBeNull();
});

it("offers settings and page display in a person tab, never while an agent is working", async () => {
  m.tabs.set("s1", { byPerson: true });
  seed("done");
  view();
  openMore();
  expect(screen.getByText("Personal profile")).toBeTruthy();
  expect(await screen.findByRole("menuitem", { name: "Site zoom (100%)" })).toBeTruthy();
  expect(screen.getByText("Simulate viewport")).toBeTruthy();
  fireEvent.click(screen.getByText("Browser settings"));
  expect(m.openSettings).toHaveBeenCalledWith("browser", "Default viewport");
  act(() => seed("working"));
  openMore();
  await screen.findByText("Browser settings");
  expect(screen.queryByText("Simulate viewport")).toBeNull();
  expect(m.navigate).not.toHaveBeenCalled();
});

it("uses the chosen provider only on explicit search and clears history when disabled", async () => {
  m.settings = { general: { browser_search_engine: "bing" } };
  seed("done", "https://one.test");
  view();
  const field = screen.getByLabelText("Page address");
  fireEvent.focus(field);
  fireEvent.change(field, { target: { value: "react docs" } });
  expect(m.navigate).not.toHaveBeenCalled();
  fireEvent.keyDown(field, { key: "Enter" });
  expect(m.navigate).toHaveBeenCalledWith("s1", "https://www.bing.com/search?q=react%20docs");
  m.settings = { general: { browser_session_history: false } };
  act(() => seed("done", "https://two.test"));
  const history = detectShortcutPlatform() === "macos" ? "y" : "h";
  expect(forwarded(history)).toBe(true);
  expect(screen.queryAllByRole("option")).toHaveLength(0);
  m.settings = {};
  act(() => seed("done", "https://three.test"));
  expect(screen.queryAllByRole("option")).toHaveLength(1);
  expect(screen.queryByText("https://one.test/")).toBeNull();
});

it("groups visits by day, clears only the selected range and keeps Undo inside the same view", () => {
  const clock = vi.spyOn(Date, "now");
  try {
    const now = new Date(2026, 7, 5, 15).getTime();
    clock.mockReturnValue(now - 24 * 3600000);
    seed("done", "https://earlier.test/notes");
    view();
    clock.mockReturnValue(now - 4 * 3600000);
    act(() => seed("done", "https://morning.test/notes"));
    clock.mockReturnValue(now);
    act(() => seed("done", "https://latest.test/notes"));
    const history = detectShortcutPlatform() === "macos" ? "y" : "h";
    expect(forwarded(history)).toBe(true);
    expect(screen.getByRole("group", { name: "Yesterday" })).toBeTruthy();
    expect(screen.getAllByRole("option")).toHaveLength(3);
    fireEvent.click(screen.getByRole("radio", { name: "Last hour" }));
    fireEvent.click(screen.getByRole("button", { name: "Clear list" }));
    expect(screen.getAllByRole("option")).toHaveLength(2);
    expect(screen.queryByText("https://latest.test/notes")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    expect(screen.getAllByRole("option")).toHaveLength(3);
    const search = screen.getByLabelText("Search browser history");
    fireEvent.change(search, { target: { value: "notes latest" } });
    expect(screen.getAllByRole("option")).toHaveLength(1);
    fireEvent.keyDown(search, { key: "Delete", shiftKey: true });
    expect(screen.queryByRole("option")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    fireEvent.click(screen.getByRole("radio", { name: "Today" }));
    fireEvent.click(screen.getByRole("button", { name: "Clear list" }));
    fireEvent.change(search, { target: { value: "" } });
    expect(screen.getAllByRole("option")).toHaveLength(1);
    expect(screen.getByText("https://earlier.test/notes")).toBeTruthy();
    m.space = "other";
    act(() => seed("done", "https://elsewhere.test"));
    expect(forwarded(history)).toBe(true);
    expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
    expect(screen.queryByText("https://earlier.test/notes")).toBeNull();
    expect(m.navigate).not.toHaveBeenCalled();
    expect(m.close).not.toHaveBeenCalled();
  } finally {
    clock.mockRestore();
  }
});

it("opens the chosen history row in a new tab only on explicit Alt+Enter", () => {
  seed("done", "https://alpha.test/old");
  view();
  act(() => seed("done", "https://beta.test/latest"));
  const history = detectShortcutPlatform() === "macos" ? "y" : "h";
  expect(forwarded(history)).toBe(true);
  const search = screen.getByLabelText("Search browser history");
  fireEvent.keyDown(search, { key: "ArrowDown" });
  fireEvent.keyDown(search, { key: "Enter", altKey: true, isComposing: true });
  expect(m.add).not.toHaveBeenCalled();
  fireEvent.keyDown(search, { key: "Enter", altKey: true });
  expect(m.add).toHaveBeenCalledExactlyOnceWith(
    "c1",
    expect.objectContaining({ id: "v1" }),
    "https://alpha.test/old",
  );
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("routes Find to the active person page only and stops on Space changes", async () => {
  view();
  forwarded("f");
  expect(screen.queryByLabelText("Find in page")).toBeNull();
  act(() => seed("done"));
  forwarded("f");
  expect(screen.queryByLabelText("Find in page")).toBeNull();
  m.tabs.set("s1", { byPerson: true });
  act(() => seed("done"));
  expect(forwarded("f", "not-this-page")).toBe(false);
  expect(forwarded("f")).toBe(true);
  const search = screen.getByLabelText("Find in page");
  fireEvent.change(search, { target: { value: "name" } });
  fireEvent.keyDown(search, { key: "Enter" });
  const route = { id: "page-1", scopeId: "s1" };
  expect(m.invoke).toHaveBeenLastCalledWith("browser_webview_find", {
    request: { ...route, operation: "start", query: "name" },
  });
  m.space = "other";
  act(() => seed("done"));
  expect(screen.queryByLabelText("Find in page")).toBeNull();
  expect(m.invoke).toHaveBeenLastCalledWith("browser_webview_find", {
    request: { ...route, operation: "stop", query: "" },
  });
});
