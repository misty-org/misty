import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useTerminalLive } from "@features/agents/context-panel/terminal/terminalLive";
import { useTurnItemsStore } from "@features/agents/turns/turnItemsStore";
import { WorkspaceSessionView } from "./WorkspaceSessionView";
import { useWorkspaceStructuredSessionStore } from "./workspaceStructuredSessionStore";
import {
  clearWorkspacePrompt,
  readWorkspacePrompt,
  stageWorkspacePrompt,
} from "./workspaceSessionViewHelpers";

const mocks = vi.hoisted(() => ({
  sendToEngine: vi.fn(),
  cancelInvocation: vi.fn(),
  notify: vi.fn(),
}));

vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));

vi.mock("@features/agents/workScreens", () => import("@features/agents"));
vi.mock("@features/agents", async () => {
  const { useTerminalLive: realUseTerminalLive } =
    await import("@features/agents/context-panel/terminal/terminalLive");
  return {
    useOpenQuestions: () => [],
    useActionQuestions: { setState: () => undefined },
    OwnerQuestion: () => null,
    AgentAvatar: () => null,
    AgentWorkspaceFrame: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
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
    aiSurfaceAPI: { cancelInvocation: mocks.cancelInvocation },
    engineRunId: async (key: string) => key,
    sendToEngine: mocks.sendToEngine,
    useTerminalLive: realUseTerminalLive,
    watchTurnItems: vi.fn(),
  };
});

vi.mock("@features/agents/sessions", async (original) => ({
  ...(await original<object>()),
  useSessionRegistry: Object.assign(
    (selector: (s: { sessionsById: object }) => unknown) => selector({ sessionsById: {} }),
    {
      getState: () => ({ updateStatus: vi.fn() }),
    },
  ),
}));

const sessionId = "mode-terminal-agent-11111111-1111-4111-8111-111111111111";

const page = { note: null, read: async () => undefined };

/** Ends the turn the way the host says it. */
const answer = (text: string) =>
  act(() => {
    const { sessions, appendEvent } = useWorkspaceStructuredSessionStore.getState();
    for (const [id, { activeRunId }] of Object.entries(sessions))
      if (activeRunId)
        appendEvent(
          id,
          activeRunId,
          "completed",
          { text },
          {
            status: "completed",
            clearActive: true,
          },
        );
  });

function renderSession() {
  return render(
    <WorkspaceSessionView
      scope="scope"
      account="me"
      workspaceId="ws-1"
      name="misty-org"
      session={{ title: "Claude Code", target: sessionId }}
      page={page}
    />,
  );
}

beforeEach(() => {
  mocks.sendToEngine.mockReset().mockResolvedValue("run_auto_1");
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

  await waitFor(() => expect(mocks.sendToEngine).toHaveBeenCalledTimes(1));
  expect(mocks.sendToEngine).toHaveBeenCalledWith(
    expect.objectContaining({ prompt: "Explain the bug" }),
  );
  expect(readWorkspacePrompt(sessionId)).toBeUndefined();
  expect(screen.queryByLabelText("Pending prompt")).toBeNull();
  answer("Structured reply");
  expect(await screen.findByText("Structured reply")).toBeTruthy();
});

it("restores the prompt for manual retry without retry-looping when engine dispatch fails", async () => {
  mocks.sendToEngine.mockRejectedValueOnce(new Error("host offline"));
  stageWorkspacePrompt(sessionId, "retry me");
  renderSession();

  await waitFor(() => expect(mocks.sendToEngine).toHaveBeenCalledTimes(1));
  expect(mocks.notify).toHaveBeenCalledWith({ tone: "error", message: "host offline" });
  expect(readWorkspacePrompt(sessionId)).toBe("retry me");
  expect(screen.getByLabelText("Pending prompt")).toBeTruthy();

  // Manual retry succeeds
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
  });
  await waitFor(() => expect(mocks.sendToEngine).toHaveBeenCalledTimes(2));
  answer("Recovered answer");
  expect(await screen.findByText("Recovered answer")).toBeTruthy();
});
