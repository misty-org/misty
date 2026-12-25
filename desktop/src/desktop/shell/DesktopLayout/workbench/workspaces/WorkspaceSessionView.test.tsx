import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useSessionsStore } from "@/features/account";
import { useHostsStore } from "@/features/account/remote_devices";
import { useServerConversations } from "@/features/sessions";
import { useUserStore } from "@/features/account/core";
import { useTerminalLive } from "@/features/agents/context-panel/terminal/terminal_live";
import { useTurnItemsStore } from "@/features/agents/turns/turn_items_store";
import { WorkspaceSessionView } from "./WorkspaceSessionView";
import { useWorkspaceStructuredSessionStore } from "./workspace_structured_session_store";
import { clearWorkspacePrompt, stageWorkspacePrompt } from "./workspace_session_view";

const mocks = vi.hoisted(() => ({
  runOnEngine: vi.fn(),
  cancelInvocation: vi.fn(),
  invoke: vi.fn(),
  notify: vi.fn(),
  request: vi.fn(),
}));

vi.mock("@/api/client/request", () => ({ apiRequest: mocks.request, apiResponse: vi.fn() }));
vi.mock("@/api/account_events", () => ({ subscribeAccountEvents: () => () => undefined }));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));

vi.mock("@/native/invoke", () => ({
  invoke: mocks.invoke,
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
    MistyComposer: (await import("@/features/agents/conversations/composer/MistyComposer"))
      .MistyComposer,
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
    useTerminalChat: () => ({ view: <div>Legacy terminal projection</div> }),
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

const sessionId = "mode-terminal-agent-aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";

function renderSession(kind: "agent" | "terminal" = "agent") {
  return render(
    <WorkspaceSessionView
      tabs={<div>Tabs</div>}
      terminal={null}
      scope="scope"
      account="usr_alex"
      workspaceId="ws-1"
      name="misty-org"
      overview={<div>Checkout overview</div>}
      session={{
        kind,
        title: kind === "agent" ? "Claude Code" : "zsh",
        target: sessionId,
        provider: kind === "agent" ? "claude" : undefined,
        mode: kind === "agent" ? "chat" : "terminal",
      }}
    />,
  );
}

beforeEach(() => {
  useUserStore.setState({
    accountId: "usr_alex",
    me: { id: "usr_alex", username: "Alex", email: "alex@misty.test" } as never,
  });
  mocks.runOnEngine.mockReset();
  mocks.cancelInvocation.mockReset().mockResolvedValue({ state: "canceled" });
  mocks.invoke.mockReset().mockResolvedValue(true);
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
  useUserStore.setState({ accountId: "", me: null });
});

describe("WorkspaceSessionView structured sessions", () => {
  it("keeps the transcript in the main pane and offers only the Toolkit", async () => {
    mocks.runOnEngine.mockImplementation(async (input) => {
      input.onStarted?.("run_toggle_1");
      return { runId: "run_toggle_1", text: "Persisted answer" };
    });

    renderSession();

    fireEvent.change(screen.getByLabelText("Message"), { target: { value: "Hello agent" } });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Send message" }));
    });

    expect(await screen.findByText("Persisted answer")).toBeTruthy();
    expect(mocks.runOnEngine).toHaveBeenCalledTimes(1);

    expect(screen.queryByRole("button", { name: "Terminal view" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Open terminal" })).toBeNull();
    expect(screen.getByRole("button", { name: "Toolkit" })).toBeTruthy();
    expect(screen.getByText("Hello agent")).toBeTruthy();
    expect(mocks.runOnEngine).toHaveBeenCalledTimes(1);
  });

  it("supports personal prompt queue enqueue, reorder, cancel, and steer while a run is active", async () => {
    let finishFirst!: (result: { runId: string; text: string }) => void;
    mocks.runOnEngine
      .mockImplementationOnce((input) => {
        input.onStarted?.("run_q_1");
        return new Promise((resolve) => {
          finishFirst = resolve;
        });
      })
      .mockResolvedValueOnce({ runId: "run_q_2", text: "Second done" });

    renderSession();

    // Start active run
    fireEvent.change(screen.getByLabelText("Message"), { target: { value: "First task" } });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Send message" }));
    });
    await waitFor(() => expect(mocks.runOnEngine).toHaveBeenCalledOnce());
    const typing = await screen.findByText(/ is typing…$/);
    expect(typing.closest('[data-slot="typing-line"]')?.getAttribute("role")).toBe("status");
    const first = mocks.runOnEngine.mock.calls[0]![0];
    expect(first.conversationId).toMatch(/^[a-zA-Z0-9_-]{1,128}$/);
    expect(first.agent.engine).toBe("claude");
    expect(screen.queryByText("Legacy terminal projection")).toBeNull();
    expect((screen.getByLabelText("Message") as HTMLTextAreaElement).value).toBe("");

    // Enqueue 3 follow-up prompts while active run is streaming
    for (const text of ["Follow-up A", "Follow-up B", "Follow-up C"]) {
      fireEvent.change(screen.getByLabelText("Message"), { target: { value: text } });
      await act(async () => {
        fireEvent.keyDown(screen.getByLabelText("Message"), { key: "Enter" });
      });
    }

    // Still only 1 active engine run; 3 items in personal queue
    expect(mocks.runOnEngine).toHaveBeenCalledTimes(1);
    const items = screen.getAllByRole("listitem");
    expect(items.map((el) => el.textContent)).toEqual([
      expect.stringContaining("Follow-up A"),
      expect.stringContaining("Follow-up B"),
      expect.stringContaining("Follow-up C"),
    ]);

    // Reorder: move Follow-up C to front (index 0) via store helper / queue reorder
    const conversationId = `workspace:ws-1:${sessionId}`;
    const q = useWorkspaceStructuredSessionStore.getState().sessions[conversationId]!.queue;
    act(() => {
      useWorkspaceStructuredSessionStore
        .getState()
        .reorderQueue(conversationId, q[2]!.id, 0, "usr_alex");
    });
    expect(screen.getAllByRole("listitem")[0]!.textContent).toContain("Follow-up C");

    // Steer active run with Follow-up C
    const steerButtons = screen.getAllByRole("button", { name: "Steer" });
    await act(async () => {
      fireEvent.click(steerButtons[0]!);
    });
    expect(mocks.invoke).toHaveBeenCalledWith(
      "engine_steer",
      expect.objectContaining({ runId: "run_q_1", text: "Follow-up C" }),
    );
    expect(screen.queryByText("Follow-up C")).toBeNull();

    // Cancel Follow-up B
    const cancelButtons = screen.getAllByRole("button", { name: "Cancel queued prompt" });
    fireEvent.click(cancelButtons[1]!);
    expect(screen.queryByText("Follow-up B")).toBeNull();
    expect(screen.getByText("Follow-up A")).toBeTruthy();

    // Completing first run automatically dispatches remaining queued prompt ("Follow-up A")
    await act(async () => {
      finishFirst({ runId: "run_q_1", text: "First done" });
    });
    await waitFor(() => expect(mocks.runOnEngine).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByText(/ is typing…$/)).toBeNull());
    expect(mocks.runOnEngine).toHaveBeenLastCalledWith(
      expect.objectContaining({ prompt: "Follow-up A", conversationId: first.conversationId }),
    );
  });

  it("keeps the composer usable after a failed start", async () => {
    mocks.runOnEngine
      .mockRejectedValueOnce(new Error("Provider offline"))
      .mockResolvedValueOnce({ runId: "retry", text: "Recovered" });
    renderSession();
    const field = screen.getByLabelText("Message") as HTMLTextAreaElement;
    fireEvent.change(field, { target: { value: "Hello" } });
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));
    await waitFor(() => expect(mocks.notify).toHaveBeenCalled());
    expect(field.value).toBe("Hello");
    expect(screen.queryByText("This is the start of the conversation.")).toBeNull();
    expect(screen.queryByText("This task didn’t finish")).toBeNull();
    expect(screen.queryByText("Run failed")).toBeNull();
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
    expect(document.querySelector(".misty-scrollbar-composer .agent-message-user")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));
    expect(await screen.findByText("Recovered")).toBeTruthy();
  });

  it("keeps legacy shell sessions out of the conversation pane", () => {
    renderSession("terminal");
    expect(screen.queryByTestId("terminal-view")).toBeNull();
    expect(screen.getByText(/Toolkit → Terminal/)).toBeTruthy();
    expect(document.querySelector('[data-slot="workspace-agent-chat-stream"]')).toBeNull();
    expect(screen.queryByLabelText("Message")).toBeNull();
  });

  it("forwards the verified workspace checkout folder and preserves transcript across legacy-colon to registered session adoption", async () => {
    mocks.runOnEngine
      .mockResolvedValueOnce({ runId: "run_folder_1", text: "Marker is ORBIT-A." })
      .mockResolvedValueOnce({ runId: "run_folder_2", text: "README summarized." });

    render(
      <WorkspaceSessionView
        tabs={<div>Tabs</div>}
        terminal={null}
        scope="scope"
        account="usr_alex"
        workspaceId="ws-orbit-a"
        name="Orbit"
        folder="/tmp/lab/orbit-a"
        session={{
          kind: "agent",
          title: "Claude Code",
          target: "legacy:runtime:with:colons",
          provider: "claude",
          mode: "chat",
        }}
      />,
    );

    fireEvent.change(screen.getByLabelText("Message"), {
      target: { value: "Read HOST.txt" },
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Send message" }));
    });
    await waitFor(() => expect(mocks.runOnEngine).toHaveBeenCalledTimes(1));
    expect(mocks.runOnEngine.mock.calls[0]![0]).toMatchObject({
      workspaceFolder: "/tmp/lab/orbit-a",
      agent: { engine: "claude" },
    });
    expect(mocks.runOnEngine.mock.calls[0]![0].conversationId).toMatch(/^[A-Za-z0-9_-]{1,128}$/);
    expect(await screen.findByText("Marker is ORBIT-A.")).toBeTruthy();

    // Adopting legacy colon conversation into a registered session ID preserves runs without loss.
    const legacyKey = "workspace:ws-orbit-a:legacy:runtime:with:colons";
    act(() => {
      useWorkspaceStructuredSessionStore
        .getState()
        .adoptConversation(legacyKey, "sess_registered_1");
    });
    const adopted = useWorkspaceStructuredSessionStore.getState().sessions["sess_registered_1"];
    expect(adopted?.runs).toHaveLength(1);
    expect(adopted?.runs[0]?.run.prompt).toBe("Read HOST.txt");
    expect(useWorkspaceStructuredSessionStore.getState().sessions[legacyKey]).toBeUndefined();
  });

  describe("a conversation another computer runs", () => {
    const other = "sess_other";
    const answered = (id: string, minute: string, text: string) => ({
      change: Number(minute),
      document: {
        run: {
          id,
          owner_user_id: "usr_alex",
          session_id: other,
          prompt: `Ask ${id}`,
          created_at: `2026-12-22T10:${minute}:00.000Z`,
        },
        events: [{ run_id: id, seq: 1, kind: "completed", payload: { text } }],
        status: "completed",
      },
    });
    const open = () =>
      render(
        <WorkspaceSessionView
          tabs={null}
          terminal={null}
          scope="scope"
          account="usr_alex"
          workspaceId="ws-1"
          name="misty-org"
          session={{
            kind: "agent",
            title: "Fix it",
            target: other,
            provider: "claude",
            mode: "chat",
          }}
        />,
      );
    beforeEach(() => {
      useSessionsStore.setState({ sessions: [{ current: true, device_id: "here" }] as never });
      useServerConversations.setState({
        account: "usr_alex",
        byId: { [other]: { id: other, device_id: "studio", engine_id: "claude" } as never },
      });
      useHostsStore.setState({
        devices: [{ id: "studio", name: "Mac Studio" }] as never,
        load: async () => undefined as never,
      });
    });
    afterEach(() => useServerConversations.setState({ account: "", byId: {} }));

    it("loads earlier turns from another computer and lets the owner continue here", async () => {
      let turnCall = 0;
      mocks.request.mockImplementation(async (path: string) => {
        if (path.includes("/me/devices")) return { devices: [] };
        turnCall += 1;
        return turnCall === 1
          ? { turns: [answered("r2", "20", "Second answer")], has_more: true }
          : { turns: [answered("r1", "10", "First answer")], has_more: false };
      });
      open();
      expect(await screen.findByText("Second answer")).toBeTruthy();
      expect(screen.getByText(/Recent messages came along/)).toBeTruthy();
      expect(screen.getByLabelText("Message")).toBeTruthy();
      fireEvent.scroll(document.querySelector('[data-slot="workspace-agent-chat-stream"]')!);
      expect(await screen.findByText("First answer")).toBeTruthy();
      expect(mocks.request.mock.calls.some(([path]) => String(path).includes("before=r2"))).toBe(
        true,
      );
    });

    it("says when it can't be loaded, and tries again", async () => {
      let failedOnce = false;
      mocks.request.mockImplementation(async (path: string) => {
        if (path.includes("/me/devices")) return { devices: [] };
        if (!failedOnce) {
          failedOnce = true;
          throw new Error("offline");
        }
        return { turns: [answered("r1", "10", "Here again")] };
      });
      open();
      expect(await screen.findByText("Couldn’t load this conversation")).toBeTruthy();
      fireEvent.click(screen.getByRole("button", { name: "Try again" }));
      expect(await screen.findByText("Here again")).toBeTruthy();
    });
  });

  describe("files", () => {
    const composer = () => screen.getByRole<HTMLTextAreaElement>("textbox");
    const attach = (...files: File[]) =>
      fireEvent.paste(composer(), { clipboardData: { files, items: [], getData: () => "" } });
    const notes = () => new File(["hello"], "notes.txt", { type: "text/plain" });
    const asData = {
      name: "notes.txt",
      mimeType: "text/plain",
      dataUrl: "data:text/plain;base64,aGVsbG8=",
    };
    const send = () =>
      fireEvent.click(screen.getByRole("button", { name: /^(Send message|Queue)$/ }));

    it("sends a file without words, and puts it back when that fails", async () => {
      mocks.runOnEngine.mockResolvedValueOnce({ text: "", error: "No room." });
      renderSession();
      attach(notes());
      await screen.findByText("notes.txt");
      send();
      await waitFor(() => expect(mocks.runOnEngine).toHaveBeenCalledOnce());
      expect(mocks.runOnEngine.mock.calls[0][0]).toMatchObject({
        prompt: "Look at the attached file.",
        files: [asData],
      });
      await waitFor(() => expect(mocks.notify).toHaveBeenCalled());
      expect(composer().value).toBe("");
      mocks.runOnEngine.mockResolvedValueOnce({ text: "Read it" });
      await waitFor(() =>
        expect(screen.getByRole("button", { name: /Remove notes.txt/ })).toBeTruthy(),
      );
      send();
      await waitFor(() => expect(mocks.runOnEngine).toHaveBeenCalledTimes(2));
      expect(mocks.runOnEngine.mock.calls[1][0].files).toEqual([asData]);
      await waitFor(() =>
        expect(screen.queryByRole("button", { name: /Remove notes.txt/ })).toBeNull(),
      );
    });

    it("keeps a queued message's file with it", async () => {
      let finish = (_: { text: string }) => {};
      mocks.runOnEngine.mockImplementationOnce(() => new Promise((done) => (finish = done)));
      renderSession();
      fireEvent.change(composer(), { target: { value: "first" } });
      send();
      await waitFor(() => expect(mocks.runOnEngine).toHaveBeenCalledOnce());
      attach(notes());
      await screen.findByText("notes.txt");
      fireEvent.change(composer(), { target: { value: "then this" } });
      send();
      expect(await screen.findByText("then this (with notes.txt)")).toBeTruthy();
      expect(screen.queryByRole("button", { name: "Steer" })).toBeNull();
      mocks.runOnEngine.mockResolvedValueOnce({ text: "ok" });
      await act(async () => finish({ text: "done" }));
      await waitFor(() => expect(mocks.runOnEngine).toHaveBeenCalledTimes(2));
      expect(mocks.runOnEngine.mock.calls[1][0]).toMatchObject({
        prompt: "then this",
        files: [asData],
      });
    });

    it("sends a new chat's first message with its files", async () => {
      mocks.runOnEngine.mockResolvedValue({ text: "ok" });
      stageWorkspacePrompt(sessionId, "read this", [asData]);
      renderSession();
      await waitFor(() => expect(mocks.runOnEngine).toHaveBeenCalledOnce());
      expect(mocks.runOnEngine.mock.calls[0][0]).toMatchObject({
        prompt: "read this",
        files: [asData],
      });
    });
  });
});
