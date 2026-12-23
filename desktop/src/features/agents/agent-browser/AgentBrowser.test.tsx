import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { NoticeViewport } from "@misty/ui";
import { AgentBrowser } from "./AgentBrowser";
import { updateBrowserTab, useAgentBrowser } from "./agent_browser_store";
import { useBrowserLog } from "@/features/agents/browser-log/browser_log_store";

const m = vi.hoisted(() => ({
  openTab: vi.fn(),
  invoke: vi.fn(),
  pause: vi.fn(),
  resume: vi.fn(),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: m.invoke }));
vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: { pauseInvocation: m.pause, resumeInvocation: m.resume },
}));
vi.mock("@/features/browser", async () => ({
  ...(await import("@/features/browser/webviews/BrowserNavigationButtons")),
  SignInsButton: () => <button type="button">Sign-ins</button>,
}));
vi.mock("./AgentBrowserStage", () => ({
  AgentBrowserStage: (props: { locked: boolean }) => (
    <div>Stage {props.locked ? "locked" : "open"}</div>
  ),
}));
vi.mock("./AgentViewSwitcher", () => ({ AgentViewSwitcher: () => null }));
vi.mock("@/features/agents/tabs/agent_tabs", () => ({
  agentTab: () => ({ runId: "run-1" }),
  openPersonAgentTab: m.openTab,
}));
vi.mock("@/features/agents/browser-log/BrowserLog", () => ({
  BrowserLog: (props: { runId: string }) => <div>Log of {props.runId}</div>,
}));

function seed(status: "working" | "done" = "working", extra = {}) {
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
    tabs: {
      s1: { scopeId: "s1", viewId: "page-1", title: "", url: "https://www.example.com/a" },
    },
  });
}

const view = () =>
  render(
    <>
      <AgentBrowser conversationId="c1" />
      <NoticeViewport />
    </>,
  );
const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const more = (name: string) => {
  fireEvent.pointerDown(screen.getByRole("button", { name: "More" }), { button: 0 });
  fireEvent.click(screen.getByRole("menuitem", { name }));
};

beforeEach(() => {
  m.invoke.mockReset().mockResolvedValue(undefined);
  m.pause.mockReset().mockResolvedValue(true);
  m.resume.mockReset().mockResolvedValue(true);
  useBrowserLog.setState({ chats: {} });
  seed();
});
afterEach(cleanup);

it("starts a page of the person's own when the chat has none", () => {
  render(<AgentBrowser conversationId="none" />);
  expect(m.openTab).toHaveBeenCalledExactlyOnceWith("none", undefined);
  expect(screen.getByLabelText("Starting browser")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Sign-ins" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: /new tab/i })).toBeNull();
  cleanup();
  view();
  expect(screen.queryByRole("textbox")).toBeNull();
  expect(screen.queryByRole("button", { name: /extensions|downloads/i })).toBeNull();
});

it("locks the page while the agent works, and lets the person take over and hand it back", async () => {
  view();
  expect(screen.getByText("Stage locked")).toBeTruthy();
  expect(screen.getByLabelText("Page address").textContent).toBe("example.com");
  press("Take over");
  expect(await screen.findByText("Stage open")).toBeTruthy();
  expect(m.pause).toHaveBeenCalledWith("run-1");
  press("Resume");
  expect(await screen.findByText("Stage locked")).toBeTruthy();
  expect(m.resume).toHaveBeenCalledWith("run-1");
});

it("says when the page can't be taken over or handed back", async () => {
  m.pause.mockResolvedValueOnce(false);
  view();
  press("Take over");
  expect(await screen.findByText("Couldn't take over the page. Try again.")).toBeTruthy();
  press("Take over");
  await screen.findByText("Stage open");
  m.resume.mockRejectedValueOnce(new Error("gone"));
  press("Resume");
  expect(await screen.findByText(/Couldn't hand the page back/)).toBeTruthy();
});

it("travels, stops and reloads once the agent is done", () => {
  seed("done");
  view();
  for (const [name, command] of [
    ["Back", "browser_webview_back"],
    ["Forward", "browser_webview_forward"],
    ["Stop loading", "browser_webview_stop"],
    ["Reload", "browser_webview_reload"],
  ] as const) {
    act(() => updateBrowserTab("s1", { loading: name === "Stop loading" }));
    press(name);
    expect(m.invoke).toHaveBeenCalledWith(command, { request: { id: "page-1" } });
  }
  expect(screen.queryByRole("button", { name: "Take over" })).toBeNull();
});

it("opens the browser log and goes back to the page", () => {
  view();
  more("Browser log");
  expect(screen.getByText("Log of run-1")).toBeTruthy();
  press("Back to the page");
  expect(screen.getByText("Stage locked")).toBeTruthy();
});

it("shrinks into a picture", () => {
  view();
  more("Shrink to a picture");
  expect(useAgentBrowser.getState().chats.c1!.detached).toBe(true);
});
