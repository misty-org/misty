import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useTerminalLive } from "@/features/agents/context-panel/terminal/terminal_live";
import { useTurnItemsStore } from "@/features/agents/turns/turn_items_store";
import { WorkspaceSessionView } from "./WorkspaceSessionView";
import { useWorkspaceStructuredSessionStore } from "./workspace_structured_session_store";
import {
  clearWorkspacePrompt,
  readWorkspacePrompt,
  stageWorkspacePrompt,
} from "./workspace_session_view";

const mocks = vi.hoisted(() => ({
  runOnEngine: vi.fn(),
  cancelInvocation: vi.fn(),
  notify: vi.fn(),
}));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));

vi.mock("@/desktop/shell/DesktopLayout/workbench/WorkspaceDeviceMenu", () => ({
  WorkspaceDeviceMenu: () => <button type="button">Mac</button>,
}));

vi.mock("@/features/agents/work_screens", () => import("@/features/agents"));
vi.mock("@/features/agents", async () => {
  const { useTerminalLive: realUseTerminalLive } =
    await import("@/features/agents/context-panel/terminal/terminal_live");
  return {
    AgentAvatar: () => null,
    AgentWorkspaceFrame: ({
      header,
      overview,
      children,
    }: {
      header?: React.ReactNode;
      overview?: React.ReactNode;
      children: React.ReactNode;
    }) => (
      <div>
        {header}
        {overview ? <div data-testid="overview-slot">{overview}</div> : null}
        {children}
      </div>
    ),
    DraftDictation: () => null,
    MistyComposer: ({
      value,
      onChange,
      onSubmit,
      placeholder,
    }: {
      value: string;
      onChange(v: string): void;
      onSubmit(): void;
      placeholder?: string;
    }) => (
      <form
        data-testid="misty-composer"
        onSubmit={(e) => {
          e.preventDefault();
          onSubmit();
        }}
      >
        <input
          aria-label="Composer"
          value={value}
          placeholder={placeholder}
          onChange={(e) => onChange(e.target.value)}
        />
        <button type="submit">Send composer</button>
      </form>
    ),
    TerminalView: () => <div data-testid="terminal-view" />,
    aiSurfaceAPI: { cancelInvocation: mocks.cancelInvocation },
    chatToolInfo: { activity: { name: "Overview", icon: () => null } },
    runOnEngine: mocks.runOnEngine,
    sidePanelShown: () => false,
    useSidePanel: Object.assign(
      (selector: (s: { panes: string[]; activity: boolean }) => unknown) =>
        selector({ panes: [], activity: false }),
      {
        getState: () => ({ toggleActivity: vi.fn(), togglePanel: vi.fn() }),
      },
    ),
    useTerminalChat: () => ({ view: undefined }),
    useTerminalLive: realUseTerminalLive,
    watchTurnItems: vi.fn(),
  };
});

vi.mock("@/features/sessions", async (original) => ({
  ...(await original<object>()),
  useSessionRegistry: Object.assign(
    (selector: (s: { findByRuntimeId: () => undefined; sessionsById: object }) => unknown) =>
      selector({ findByRuntimeId: () => undefined, sessionsById: {} }),
    {
      getState: () => ({ updateStatus: vi.fn() }),
    },
  ),
}));

const sessionId = "mode-terminal-agent-11111111-1111-4111-8111-111111111111";

function renderSession() {
  return render(
    <WorkspaceSessionView
      tabs={<div>Tabs</div>}
      terminal={null}
      scope="scope"
      account="me"
      workspaceId="ws-1"
      name="misty-org"
      overview={<div>Checkout overview</div>}
      session={{ kind: "agent", title: "Claude Code", target: sessionId, mode: "chat" }}
    />,
  );
}

beforeEach(() => {
  mocks.runOnEngine.mockReset().mockImplementation(async (input) => {
    input.onStarted?.("run_auto_1");
    input.onText?.("Structured reply");
    return { runId: "run_auto_1", text: "Structured reply" };
  });
  mocks.cancelInvocation.mockReset().mockResolvedValue({ state: "canceled" });
  mocks.notify.mockReset();
  clearWorkspacePrompt(sessionId);
  useTerminalLive.setState({ byId: {} });
  useWorkspaceStructuredSessionStore.getState().resetAll();
  useTurnItemsStore.setState({ byRun: {} });
});

afterEach(() => {
  cleanup();
  clearWorkspacePrompt(sessionId);
  useTerminalLive.setState({ byId: {} });
  useWorkspaceStructuredSessionStore.getState().resetAll();
  useTurnItemsStore.setState({ byRun: {} });
});

it("dispatches a staged workspace prompt once through the structured engine runner", async () => {
  stageWorkspacePrompt(sessionId, "Explain the bug");
  renderSession();

  await waitFor(() => expect(mocks.runOnEngine).toHaveBeenCalledTimes(1));
  expect(mocks.runOnEngine).toHaveBeenCalledWith(
    expect.objectContaining({ prompt: "Explain the bug" }),
  );
  expect(readWorkspacePrompt(sessionId)).toBeUndefined();
  expect(screen.queryByLabelText("Pending prompt")).toBeNull();
  expect(await screen.findByText("Structured reply")).toBeTruthy();
});

it("restores the prompt for manual retry without retry-looping when engine dispatch fails", async () => {
  mocks.runOnEngine.mockRejectedValueOnce(new Error("host offline"));
  stageWorkspacePrompt(sessionId, "retry me");
  renderSession();

  await waitFor(() => expect(mocks.runOnEngine).toHaveBeenCalledTimes(1));
  expect(mocks.notify).toHaveBeenCalledWith({ tone: "error", message: "host offline" });
  expect(readWorkspacePrompt(sessionId)).toBe("retry me");
  expect(screen.getByLabelText("Pending prompt")).toBeTruthy();

  // Manual retry succeeds
  mocks.runOnEngine.mockResolvedValueOnce({ runId: "run_retry_2", text: "Recovered answer" });
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
  });
  await waitFor(() => expect(mocks.runOnEngine).toHaveBeenCalledTimes(2));
  expect(await screen.findByText("Recovered answer")).toBeTruthy();
});
