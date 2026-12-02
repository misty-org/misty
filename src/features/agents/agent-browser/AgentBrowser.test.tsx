import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  invoke: vi.fn(),
  pause: vi.fn(),
  resume: vi.fn(),
  navigate: vi.fn(),
  tabs: new Map<string, { runId?: string; byPerson?: boolean }>(),
  pick: {
    local: false,
    picking: false,
    pick: null as unknown,
    sent: false,
    error: "",
    toggle: vi.fn(),
    send: vi.fn(),
    clear: vi.fn(),
    dismissError: vi.fn(),
  },
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: m.invoke }));
vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: { pauseInvocation: m.pause, resumeInvocation: m.resume },
}));
vi.mock("@/features/browser", () => ({
  BrowserNavigationButtons: (props: {
    onTravel(d: number): void;
    onStop(): void;
    onReload(): void;
    reloadDisabled: boolean;
  }) => (
    <>
      <button type="button" onClick={() => props.onTravel(-1)}>
        Back
      </button>
      <button type="button" onClick={() => props.onTravel(1)}>
        Forward
      </button>
      <button type="button" onClick={props.onStop}>
        Stop
      </button>
      <button type="button" disabled={props.reloadDisabled} onClick={props.onReload}>
        Reload
      </button>
    </>
  ),
}));
vi.mock("./AgentBrowserStage", () => ({
  AgentBrowserStage: (props: { locked: boolean }) => (
    <div>Stage {props.locked ? "locked" : "open"}</div>
  ),
}));
vi.mock("./AgentBrowserTabs", () => ({ AgentBrowserTabs: () => <div>Tabs</div> }));
vi.mock("./AgentViewSwitcher", () => ({ AgentViewSwitcher: () => <div>Views</div> }));
vi.mock("@/features/agents/tabs/agent_person_tabs", () => ({ navigateShownTab: m.navigate }));
vi.mock("@/features/agents/tabs/agent_tabs", () => ({
  agentTab: (scope: string) => m.tabs.get(scope),
}));
vi.mock("@/features/agents/browser-log/BrowserLog", () => ({
  BrowserLog: (props: { runId: string }) => <div>Log of {props.runId}</div>,
}));
vi.mock("./PickedElementCard", () => ({
  PickedElementCard: (props: { onSend(): void }) => (
    <button type="button" onClick={props.onSend}>
      Send element
    </button>
  ),
}));
vi.mock("./use_element_pick", () => ({ useElementPick: () => m.pick }));

import { NoticeViewport } from "@misty/ui";
import { AgentBrowser } from "./AgentBrowser";
import { useAgentBrowser } from "./agent_browser_store";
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
  m.tabs.set("s1", { runId: "run-1" });
  m.invoke.mockReset().mockResolvedValue(undefined);
  m.pause.mockReset().mockResolvedValue(true);
  m.resume.mockReset().mockResolvedValue(true);
  m.navigate.mockReset();
  m.pick = { ...m.pick, local: false, picking: false, pick: null, error: "" };
  useBrowserLog.setState({ chats: {} });
  seed();
  vi.spyOn(window, "requestAnimationFrame").mockImplementation(() => 0);
});
afterEach(cleanup);

describe("AgentBrowser", () => {
  it("shows nothing for a chat without an open browser", () => {
    const { container } = render(<AgentBrowser conversationId="none" />);
    expect(container.textContent).toBe("");
    seed("working", "", { hidden: true });
    expect(render(<AgentBrowser conversationId="c1" />).container.textContent).toBe("");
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
      ["Stop", "browser_webview_stop"],
      ["Reload", "browser_webview_reload"],
    ] as const) {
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
    fireEvent.click(screen.getByRole("button", { name: "Browser log" }));
    expect(screen.getByText("Log of run-1")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Back to the page" }));
    expect(screen.getByText("Stage locked")).toBeTruthy();
  });

  it("shrinks into a picture", () => {
    view();
    fireEvent.click(screen.getByRole("button", { name: "Shrink to a picture" }));
    expect(useAgentBrowser.getState().chats.c1!.detached).toBe(true);
  });

  it("offers element picking on a local page and shows the picked element", () => {
    seed("done", "http://localhost:3000/");
    m.pick = { ...m.pick, local: true, pick: { element: {} } };
    view();
    fireEvent.click(screen.getByRole("button", { name: "Pick an element" }));
    expect(m.pick.toggle).toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Send element" }));
    expect(m.pick.send).toHaveBeenCalled();
  });

  it("focuses the address of a blank tab the person opened", () => {
    m.tabs.set("s1", { byPerson: true });
    seed("done", "");
    view();
    expect(document.activeElement).toBe(screen.getByLabelText("Page address"));
  });
});
