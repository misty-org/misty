import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useHostsStore, type HostStreamEvent } from "@/features/account/devices/remote_control";
import { useBotsStore, useSessionRegistry, type BotRecord } from "@/features/sessions";
import { useTurnItemsStore } from "@/features/agents/turns/turn_items_store";
import { useBotControllerStore } from "./bot_controller";
import { BotThreadView } from "./BotThreadView";

const mocks = vi.hoisted(() => ({
  hostRemoteTurnStart: vi.fn(),
  hostRemoteTurnAnswer: vi.fn(),
  hostStopTurn: vi.fn(),
  hostSubscribe: vi.fn(),
  hostEnvironmentGet: vi.fn(),
  hostProvidersProbe: vi.fn(),
  hostBotStateGet: vi.fn(),
  hostBotDelegationDispatch: vi.fn(),
  hostBotDelegationEvent: vi.fn(),
  hostBotDelegationAnswer: vi.fn(),
  hostBotDelegationCancel: vi.fn(),
  hostBotScheduleUpsert: vi.fn(),
  hostBotScheduleSetEnabled: vi.fn(),
  hostBotScheduleDelete: vi.fn(),
  hostBotScheduleEvaluate: vi.fn(),
  invoke: vi.fn(),
  notify: vi.fn(),
  streamHandlers: new Map<
    string,
    { onData: (ev: HostStreamEvent) => void; onClose?: (reason: string) => void }
  >(),
}));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));

vi.mock("@/native/invoke", () => ({
  invoke: mocks.invoke,
}));

vi.mock("@/features/account/devices/host_transport", () => ({
  hostRemoteTurnStart: mocks.hostRemoteTurnStart,
  hostRemoteTurnAnswer: mocks.hostRemoteTurnAnswer,
  hostStopTurn: mocks.hostStopTurn,
  hostSubscribe: mocks.hostSubscribe,
  hostEnvironmentGet: mocks.hostEnvironmentGet,
  hostProvidersProbe: mocks.hostProvidersProbe,
  hostBotStateGet: mocks.hostBotStateGet,
  hostBotDelegationDispatch: mocks.hostBotDelegationDispatch,
  hostBotDelegationEvent: mocks.hostBotDelegationEvent,
  hostBotDelegationAnswer: mocks.hostBotDelegationAnswer,
  hostBotDelegationCancel: mocks.hostBotDelegationCancel,
  hostBotScheduleUpsert: mocks.hostBotScheduleUpsert,
  hostBotScheduleSetEnabled: mocks.hostBotScheduleSetEnabled,
  hostBotScheduleDelete: mocks.hostBotScheduleDelete,
  hostBotScheduleEvaluate: mocks.hostBotScheduleEvaluate,
}));

vi.mock("./use_work_composer_controls", () => ({
  useWorkComposerControls: () => ({ items: [], deviceControl: null }),
}));

vi.mock("@/features/agents", async () => {
  const { Gauge } = await import("lucide-react");
  const panelState = {
    activity: true,
    toggleActivity: () => {},
    togglePanel: () => {},
  };
  const useSidePanel = Object.assign(
    (select: (s: typeof panelState) => unknown) => select(panelState),
    { getState: () => panelState },
  );
  return {
    AgentWorkspaceFrame: ({
      header,
      activityContent,
      children,
    }: {
      header?: React.ReactNode;
      activityContent?: React.ReactNode;
      children: React.ReactNode;
    }) => (
      <div data-testid="agent-workspace-frame">
        {header}
        {children}
        {activityContent}
      </div>
    ),
    DraftDictation: () => null,
    chatToolInfo: { activity: { name: "Activity", icon: Gauge } },
    sidePanelShown: () => false,
    useSidePanel,
    MistyComposer: ({
      value,
      onChange,
      onSubmit,
      placeholder,
      disabled,
      busy,
      end,
    }: {
      value: string;
      onChange(v: string): void;
      onSubmit(): void;
      placeholder?: string;
      disabled?: boolean;
      busy?: boolean;
      end?: React.ReactNode;
    }) => (
      <form
        data-testid="misty-composer"
        onSubmit={(e) => {
          e.preventDefault();
          onSubmit();
        }}
      >
        <input
          aria-label="Bot composer"
          value={value}
          placeholder={placeholder}
          disabled={disabled}
          onChange={(e) => onChange(e.target.value)}
        />
        {end}
        <button type="submit" disabled={disabled || busy}>
          Send composer
        </button>
      </form>
    ),
  };
});

vi.mock("@/features/agents/conversations/view/AgentConversationTranscript", async () => {
  const { useTurnAnswers } = await import("@/features/agents/turns/turn_answers");
  const { useTurnItemsStore: turnStore } = await import("@/features/agents/turns/turn_items_store");
  const { itemList } = await import("@/features/agents/turns/turn_items");
  return {
    AgentConversationTranscript: ({
      view,
      emptyContent,
    }: {
      view: {
        conversation?: {
          messages: Array<{
            id: string;
            role: string;
            content: string;
            state?: string;
            invocationId?: string;
          }>;
        };
        working?: boolean;
      };
      emptyContent?: React.ReactNode;
    }) => {
      const turnAnswers = useTurnAnswers();
      const byRun = turnStore((s) => s.byRun);
      if (!view.conversation?.messages.length) {
        return <div data-testid="agent-transcript-empty">{emptyContent}</div>;
      }
      return (
        <div
          data-testid="agent-conversation-transcript"
          data-working={String(Boolean(view.working))}
        >
          {view.conversation.messages.map((msg) => {
            const items = itemList(msg.invocationId ? byRun[msg.invocationId] : undefined);
            const approvals = items.filter((item) => item.type === "approval_request");
            return (
              <div key={msg.id} data-role={msg.role} data-state={msg.state}>
                <span>{msg.content}</span>
                {approvals.map((item) =>
                  item.type === "approval_request" && !item.answer ? (
                    <div key={item.id} data-testid={`inline-approval-${item.requestId}`}>
                      <span>{item.prompt}</span>
                      <button
                        type="button"
                        onClick={() =>
                          void turnAnswers.answer(msg.invocationId!, item.requestId, {
                            decision: "allow_once",
                          })
                        }
                      >
                        Approve once
                      </button>
                    </div>
                  ) : null,
                )}
              </div>
            );
          })}
        </div>
      );
    },
  };
});

function makeOnlineHost(id = "homelab-1", name = "Homelab") {
  return {
    id,
    name,
    platform: "linux",
    kind: "computer",
    online: true,
    remote_control: true,
    is_main: false,
    last_seen_at: Date.now(),
  } as unknown as ReturnType<typeof useHostsStore.getState>["devices"][number];
}

function makeBot(overrides: Partial<BotRecord> = {}): BotRecord {
  return {
    botId: overrides.botId ?? "bot_ops",
    account: overrides.account ?? "acc_1",
    name: overrides.name ?? "Ops Bot",
    deviceId: overrides.deviceId ?? "homelab-1",
    deviceName: overrides.deviceName ?? "Homelab",
    provider: overrides.provider ?? "claude",
    model: overrides.model ?? "claude-opus-4-6",
    instructions: overrides.instructions ?? "",
    sessionId: overrides.sessionId ?? "sess_bot_ops",
    archived: false,
    createdAt: 100,
    updatedAt: 100,
  };
}

describe("BotThreadView", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.streamHandlers.clear();
    useBotControllerStore.getState().resetAll();
    useTurnItemsStore.setState({ byRun: {} });
    useBotsStore.setState({ account: "acc_1", botsById: {}, hydrated: true });
    useSessionRegistry.setState({ account: "acc_1", sessionsById: {}, hydrated: true });
    useHostsStore.setState({
      devices: [makeOnlineHost()],
      loaded: true,
      load: vi.fn().mockResolvedValue([]),
    });
    mocks.hostEnvironmentGet.mockResolvedValue({
      root: "/srv/ops",
      sandboxProfile: "default",
      approvalPolicy: "supervised",
    });
    mocks.hostProvidersProbe.mockResolvedValue({
      providers: [{ id: "claude", installed: true, authState: "signed_in" }],
    });
    mocks.hostSubscribe.mockImplementation(async (hostId, handlers) => {
      mocks.streamHandlers.set(hostId, handlers);
      return {
        initial: { status: {}, runs: {}, terminals: [] },
        streamId: `stream_${hostId}`,
        close: () => {
          mocks.streamHandlers.delete(hostId);
        },
      };
    });
    mocks.hostRemoteTurnAnswer.mockResolvedValue({ ok: true });
    mocks.hostBotStateGet.mockResolvedValue({
      delegations: [],
      schedules: [],
      reconciled_after_restart: false,
      last_evaluated_ms: 0,
    });
    mocks.hostBotDelegationDispatch.mockImplementation(async (_hostId, params) => ({
      delegation: {
        ...params,
        delegation_id: params.delegation_id || "dlg_host_1",
        run_id: params.run_id || "drun_host_1",
        target_device_name: params.target_device_name || params.target_device_id,
        status: params.target_online === false ? "offline_blocked" : "accepted",
        output: "",
        pending_approvals: [],
        created_at_ms: Date.now(),
        updated_at_ms: Date.now(),
      },
      idempotent_replay: false,
    }));
    mocks.hostBotDelegationEvent.mockResolvedValue({ delegation: null });
    mocks.hostBotDelegationAnswer.mockResolvedValue({ ok: true });
    mocks.hostBotDelegationCancel.mockResolvedValue({ ok: true });
    mocks.hostBotScheduleUpsert.mockResolvedValue({ schedule: null });
    mocks.hostBotScheduleSetEnabled.mockResolvedValue({ schedule: null });
    mocks.hostBotScheduleDelete.mockResolvedValue({ deleted: true });
    mocks.hostBotScheduleEvaluate.mockResolvedValue({ outcomes: [] });
  });

  afterEach(() => {
    cleanup();
  });

  it("renders via AgentConversationTranscript + MistyComposer, never completes on accepted ack, streams engine.* events, and sends canonical RequestAnswer", async () => {
    const bot = makeBot();
    useBotsStore.setState({ botsById: { [bot.botId]: bot } });
    useSessionRegistry.getState().upsertSession({
      sessionId: bot.sessionId,
      account: bot.account,
      workspaceId: `bot:${bot.botId}`,
      workspaceName: bot.name,
      checkoutId: "bot",
      activeDeviceId: bot.deviceId,
      activeDeviceName: bot.deviceName,
      agentName: bot.name,
      provider: bot.provider,
      model: bot.model,
      status: "idle",
      statusDetail: "",
    });

    let capturedRequestIdBeforeStart: string | undefined;
    mocks.hostRemoteTurnStart.mockImplementation(async (_hostId, params) => {
      // Verify request_id was persisted in BotControllerStore BEFORE hostRemoteTurnStart was called!
      const runs = useBotControllerStore.getState().threadsByBotId[bot.botId]?.runs ?? [];
      capturedRequestIdBeforeStart = runs[0]?.requestId;
      expect(capturedRequestIdBeforeStart).toBe(params.request_id);
      return {
        accepted: true,
        session: params.session,
        run_id: params.run_id,
        request_id: params.request_id,
        outcome: "accepted",
        raw: "SHOULD_NEVER_BE_SHOWN_AS_COMPLETED_ANSWER",
      };
    });

    render(<BotThreadView botId={bot.botId} />);

    // Uses MistyComposer, no raw textarea
    expect(screen.getByTestId("misty-composer")).toBeTruthy();
    await waitFor(() => {
      expect(mocks.hostSubscribe).toHaveBeenCalledWith("homelab-1", expect.any(Object));
    });

    fireEvent.change(screen.getByLabelText("Bot composer"), {
      target: { value: "Check Orbit deployments" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Send composer" }));

    await waitFor(() => {
      expect(mocks.hostRemoteTurnStart).toHaveBeenCalledTimes(1);
    });

    // Ack must NEVER mark the turn completed or leak ack.raw as assistant output!
    expect(capturedRequestIdBeforeStart).toMatch(/^req_/);
    const activeRun = useBotControllerStore.getState().threadsByBotId[bot.botId]?.runs[0];
    expect(activeRun?.status).toBe("accepted");
    expect(screen.queryByText(/SHOULD_NEVER_BE_SHOWN_AS_COMPLETED_ANSWER/)).toBeNull();
    expect(screen.getByTestId("agent-conversation-transcript").getAttribute("data-working")).toBe(
      "true",
    );

    const handler = mocks.streamHandlers.get("homelab-1");
    expect(handler).toBeDefined();

    // Terminal byte/state events must be strictly ignored.
    act(() => {
      handler?.onData({
        event: "terminal.state",
        id: "pty-1",
        state: "running",
      });
    });

    // Structured engine.output delta streams in.
    act(() => {
      handler?.onData({
        event: "engine.output",
        session: bot.sessionId,
        run_id: activeRun!.run.id,
        output: { type: "text_delta", delta: "Checking Orbit..." },
      });
    });

    await waitFor(() => {
      expect(screen.getByText("Checking Orbit...")).toBeTruthy();
    });
    expect(useBotControllerStore.getState().threadsByBotId[bot.botId]?.runs[0]?.status).toBe(
      "streaming",
    );

    // Structured engine.gate surfaces inline approval card via AgentConversationTranscript.
    act(() => {
      handler?.onData({
        event: "engine.gate",
        session: bot.sessionId,
        run_id: activeRun!.run.id,
        request_id: "apr_deploy_1",
        gate: { tool: "bash", summary: "Run kubectl get pods" },
      });
    });

    await waitFor(() => {
      expect(screen.getByTestId("inline-approval-apr_deploy_1")).toBeTruthy();
    });
    expect(useBotControllerStore.getState().threadsByBotId[bot.botId]?.runs[0]?.status).toBe(
      "needs_input",
    );

    // Clicking Approve sends canonical RequestAnswer to the exact worker device & session!
    fireEvent.click(screen.getByRole("button", { name: "Approve once" }));
    await waitFor(() => {
      expect(mocks.hostRemoteTurnAnswer).toHaveBeenCalledWith("homelab-1", {
        session: bot.sessionId,
        request_id: "apr_deploy_1",
        answer: {
          kind: "approval",
          answer: { decision: "allow_once" },
        },
      });
    });

    // Terminal completion event transitions to completed and ends working state.
    act(() => {
      handler?.onData({
        event: "engine.output",
        session: bot.sessionId,
        run_id: activeRun!.run.id,
        output: { type: "completed", text: "Checking Orbit... All pods healthy." },
      });
    });

    await waitFor(() => {
      expect(screen.getByText("Checking Orbit... All pods healthy.")).toBeTruthy();
    });
    expect(useBotControllerStore.getState().threadsByBotId[bot.botId]?.runs[0]?.status).toBe(
      "completed",
    );
    expect(screen.getByTestId("agent-conversation-transcript").getAttribute("data-working")).toBe(
      "false",
    );
  });

  it("blocks execution read-only for legacy local Bots and offline dedicated computers without fallback", () => {
    const legacyBot = makeBot({
      botId: "bot_local",
      deviceId: "local",
      deviceName: "This computer",
    });
    useBotsStore.setState({ botsById: { [legacyBot.botId]: legacyBot } });

    const { rerender } = render(<BotThreadView botId={legacyBot.botId} />);
    expect(screen.getByTestId("bot-blocked-banner")).toBeTruthy();
    expect(screen.getByText(/legacy Bot is bound to this computer/i)).toBeTruthy();
    expect((screen.getByLabelText("Bot composer") as HTMLInputElement).disabled).toBe(true);

    // Offline dedicated computer
    const offlineBot = makeBot({
      botId: "bot_off",
      deviceId: "offline-dev",
      deviceName: "Mac Studio",
    });
    useBotsStore.setState({ botsById: { [offlineBot.botId]: offlineBot } });
    rerender(<BotThreadView botId={offlineBot.botId} />);
    expect(screen.getByText(/is offline \(read-only\)/i)).toBeTruthy();
    expect(screen.getByText(/will not silently fall back/i)).toBeTruthy();
    expect((screen.getByLabelText("Bot composer") as HTMLInputElement).disabled).toBe(true);
  });

  it("wires Delegate and Schedule controls directly to authoritative BotWorker RPCs on dedicated host C", async () => {
    const bot = makeBot({
      botId: "bot_harbor",
      name: "Harbor",
      deviceId: "dev_c",
      deviceName: "Bot Host C",
    });
    useBotsStore.setState({ botsById: { [bot.botId]: bot } });
    useHostsStore.setState({
      devices: [makeOnlineHost("dev_c", "Bot Host C"), makeOnlineHost("dev_a", "Desktop A")],
      loaded: true,
      load: vi.fn().mockResolvedValue([]),
    });
    useSessionRegistry.getState().upsertSession({
      sessionId: "sess_orbit_a",
      account: "acc_1",
      workspaceId: "ws_orbit_a",
      workspaceName: "Orbit",
      checkoutId: "main",
      activeDeviceId: "dev_a",
      activeDeviceName: "Desktop A",
      agentName: "Claude",
      provider: "claude",
      model: "",
      status: "idle",
      statusDetail: "",
    });
    mocks.hostRemoteTurnStart.mockResolvedValue({
      accepted: true,
      session: "sess_orbit_a",
      run_id: "drun_a",
      request_id: "req_a",
    });

    render(<BotThreadView botId={bot.botId} />);
    await waitFor(() => expect(mocks.hostBotStateGet).toHaveBeenCalledWith("dev_c", "bot_harbor"));

    // Production caller for dispatchDelegation via UI
    fireEvent.click(screen.getByRole("button", { name: "Delegate" }));
    fireEvent.change(screen.getByPlaceholderText("Task prompt for workspace worker"), {
      target: { value: "Read HOST.txt" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Dispatch" }));

    await waitFor(() =>
      expect(mocks.hostBotDelegationDispatch).toHaveBeenCalledWith(
        "dev_c",
        expect.objectContaining({
          bot_id: "bot_harbor",
          target_device_id: "dev_a",
          target_workspace_id: "ws_orbit_a",
          prompt: "Read HOST.txt",
        }),
      ),
    );

    // Production callers for schedule upsert + evaluateDueSchedulesOnHost + setScheduleEnabled on C
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    fireEvent.change(screen.getByPlaceholderText("Schedule name"), {
      target: { value: "Nightly Orbit check" },
    });
    fireEvent.change(screen.getByPlaceholderText("Prompt to run"), {
      target: { value: "Verify HOST.txt" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() =>
      expect(mocks.hostBotScheduleUpsert).toHaveBeenCalledWith(
        "dev_c",
        expect.objectContaining({
          bot_id: "bot_harbor",
          name: "Nightly Orbit check",
          prompt: "Verify HOST.txt",
          enabled: true,
        }),
      ),
    );

    fireEvent.click(screen.getByRole("button", { name: "Run due" }));
    await waitFor(() =>
      expect(mocks.hostBotScheduleEvaluate).toHaveBeenCalledWith("dev_c", { bot_id: "bot_harbor" }),
    );

    fireEvent.click(screen.getByRole("button", { name: "Enabled" }));
    await waitFor(() =>
      expect(mocks.hostBotScheduleSetEnabled).toHaveBeenCalledWith(
        "dev_c",
        expect.any(String),
        false,
      ),
    );
  });
});
