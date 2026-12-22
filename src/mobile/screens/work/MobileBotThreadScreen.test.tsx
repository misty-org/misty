import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { FormFactorProvider, StackNavigator, TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { HostStreamEvent } from "@/features/account/devices/remote_control";
import { useBotsStore } from "@/features/sessions/bots_store";
import { useSessionRegistry } from "@/features/sessions/session_registry";
import { useMobileBotThreadsStore } from "./mobile_bot_thread";

const mocks = vi.hoisted(() => ({
  devices: [
    {
      id: "host-bot-1",
      name: "Mac Studio",
      platform: "macos",
      online: true,
      is_main: true,
      remote_control: true,
    },
  ],
  loadHosts: vi.fn().mockResolvedValue(undefined),
  hostSubscribe: vi.fn(),
  hostRemoteTurnStart: vi.fn(),
  hostRemoteTurnAnswer: vi.fn(),
  hostStopTurn: vi.fn(),
  hostBotStateGet: vi.fn().mockResolvedValue({
    delegations: [],
    schedules: [],
    reconciled_after_restart: false,
    last_evaluated_ms: 0,
  }),
  hostBotDelegationAnswer: vi.fn().mockResolvedValue({ ok: true }),
  hostBotDelegationCancel: vi.fn().mockResolvedValue({ ok: true }),
  closeStream: vi.fn(),
  onStreamData: null as ((ev: HostStreamEvent) => void) | null,
}));

vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: { id: "user-1", username: "alex" } }),
}));

vi.mock("@/features/account/devices/remote_control", () => ({
  installRemoteControlRealtime: vi.fn(),
  computerDevicesOf: (devices: unknown[]) => devices,
  useHostsStore: (
    selector: (s: { devices: typeof mocks.devices; load: typeof mocks.loadHosts }) => unknown,
  ) => selector({ devices: mocks.devices, load: mocks.loadHosts }),
}));

vi.mock("@/features/account/devices/host_transport", () => ({
  hostSubscribe: (
    hostId: string,
    handlers: { onData: (ev: HostStreamEvent) => void; onClose?: () => void },
  ) => {
    mocks.onStreamData = handlers.onData;
    return mocks.hostSubscribe(hostId, handlers);
  },
  hostRemoteTurnStart: (...args: unknown[]) => mocks.hostRemoteTurnStart(...args),
  hostRemoteTurnAnswer: (...args: unknown[]) => mocks.hostRemoteTurnAnswer(...args),
  hostStopTurn: (...args: unknown[]) => mocks.hostStopTurn(...args),
  hostBotStateGet: (...args: unknown[]) => mocks.hostBotStateGet(...args),
  hostBotDelegationAnswer: (...args: unknown[]) => mocks.hostBotDelegationAnswer(...args),
  hostBotDelegationCancel: (...args: unknown[]) => mocks.hostBotDelegationCancel(...args),
}));

const { MobileBotThreadScreen } = await import("./MobileBotThreadScreen");

function renderBotScreen(botId: string, hostId?: string) {
  return render(
    <FormFactorProvider value="touch">
      <TooltipProvider shortcutHints={false}>
        <StackNavigator
          label="Work"
          initialRoutes={[
            {
              key: `bot:${botId}`,
              render: () => <MobileBotThreadScreen botId={botId} hostId={hostId} />,
            },
          ]}
        />
      </TooltipProvider>
    </FormFactorProvider>,
  );
}

beforeEach(() => {
  mocks.onStreamData = null;
  mocks.devices = [
    {
      id: "host-bot-1",
      name: "Mac Studio",
      platform: "macos",
      online: true,
      is_main: true,
      remote_control: true,
    },
  ];
  mocks.hostSubscribe.mockResolvedValue({
    close: mocks.closeStream,
    streamId: "stream-1",
    initial: {
      status: { remote_control: true, running: 0, waiting: 0, terminals: 0, engines: 1 },
      runs: { runs: [], engines: [] },
      terminals: [],
    },
  });
  mocks.hostRemoteTurnStart.mockResolvedValue({
    accepted: true,
    session: "sess-bot-1",
    run_id: "botrun-1",
    request_id: "req-1",
  });
  mocks.hostRemoteTurnAnswer.mockResolvedValue({ ok: true });
  mocks.hostStopTurn.mockResolvedValue({ ok: true });

  useMobileBotThreadsStore.getState().reset();
  useSessionRegistry.setState({ sessionsById: {} });
  useBotsStore.setState({
    account: "user-1",
    hydrated: true,
    botsById: {
      "bot-1": {
        botId: "bot-1",
        account: "user-1",
        name: "Release Bot",
        avatar: null,
        deviceId: "host-bot-1",
        deviceName: "Mac Studio",
        locationOverride: "/repos/misty",
        provider: "codex",
        model: "gpt-5",
        instructions: "Ship safely",
        sessionId: "sess-bot-1",
        archived: false,
        createdAt: 1000,
        updatedAt: 2000,
      },
    },
  });
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("MobileBotThreadScreen", () => {
  it("sends remote turns via hostRemoteTurnStart, streams structured output, and answers approvals canonically", async () => {
    renderBotScreen("bot-1");

    expect(screen.getByText("Mac Studio · codex")).toBeTruthy();
    expect(screen.getByText("Online")).toBeTruthy();
    await waitFor(() => expect(mocks.hostSubscribe).toHaveBeenCalledWith("host-bot-1", expect.any(Object)));

    const input = screen.getByPlaceholderText("Message Release Bot…");
    fireEvent.change(input, { target: { value: "Check build status" } });
    fireEvent.click(screen.getByRole("button", { name: /send/i }));

    await waitFor(() => expect(mocks.hostRemoteTurnStart).toHaveBeenCalledTimes(1));
    const [targetHost, payload] = mocks.hostRemoteTurnStart.mock.calls[0]!;
    expect(targetHost).toBe("host-bot-1");
    expect(payload).toMatchObject({
      session: "sess-bot-1",
      provider: "codex",
      prompt: "Check build status",
      model: "gpt-5",
      location: "/repos/misty",
      instructions: "Ship safely",
    });

    const activeRunId = useMobileBotThreadsStore.getState().threadsByBotId["bot-1"]?.activeRunId;
    expect(activeRunId).toBeTruthy();

    act(() => {
      mocks.onStreamData?.({
        event: "engine.gate",
        session: "sess-bot-1",
        run_id: activeRunId!,
        request_id: "apr-42",
        gate: { tool: "bash", summary: "Run cargo test" },
      });
    });

    expect(await screen.findByText("Run cargo test")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /^allow once$/i }));

    await waitFor(() =>
      expect(mocks.hostRemoteTurnAnswer).toHaveBeenCalledWith("host-bot-1", {
        session: "sess-bot-1",
        request_id: "apr-42",
        answer: { kind: "approval", answer: { decision: "allow_once" } },
      }),
    );

    act(() => {
      mocks.onStreamData?.({
        event: "engine.output",
        session: "sess-bot-1",
        run_id: activeRunId!,
        output: { type: "completed", text: "All tests green." },
      });
    });

    expect(await screen.findByText("All tests green.")).toBeTruthy();
  });

  it("shows a read-only blocked notice and disables sending when the dedicated Bot computer is offline", () => {
    mocks.devices = [
      {
        id: "host-bot-1",
        name: "Mac Studio",
        platform: "macos",
        online: false,
        is_main: true,
        remote_control: true,
      },
    ];

    renderBotScreen("bot-1");

    expect(screen.getByText("Offline")).toBeTruthy();
    expect(
      screen.getByText(/Dedicated Bot computer "Mac Studio" is offline \(read-only\)/),
    ).toBeTruthy();
    expect(mocks.hostSubscribe).not.toHaveBeenCalled();

    const input = screen.getByPlaceholderText(
      "Read-only while Bot computer is unavailable",
    ) as HTMLTextAreaElement;
    expect(input.disabled).toBe(true);
    expect(mocks.hostRemoteTurnStart).not.toHaveBeenCalled();
  });

  it("shows a read-only blocked notice for legacy local Bots on mobile", () => {
    useBotsStore.setState({
      account: "user-1",
      hydrated: true,
      botsById: {
        "bot-local": {
          botId: "bot-local",
          account: "user-1",
          name: "Old Desktop Bot",
          avatar: null,
          deviceId: "local",
          deviceName: "This computer",
          locationOverride: null,
          provider: "claude",
          model: "",
          instructions: "",
          sessionId: "sess-local",
          archived: false,
          createdAt: 1000,
          updatedAt: 2000,
        },
      },
    });

    renderBotScreen("bot-local");

    expect(screen.getByText("Read-only")).toBeTruthy();
    expect(
      screen.getByText(/legacy Bot is bound to a desktop computer \(local\) and is read-only/i),
    ).toBeTruthy();
    expect(mocks.hostSubscribe).not.toHaveBeenCalled();
  });

  it("handles revoked or unknown Bot deep links gracefully without leaking private content", () => {
    renderBotScreen("bot-revoked");
    expect(screen.getByText("Bot unavailable")).toBeTruthy();
    expect(screen.queryByText("Release Bot")).toBeNull();
    expect(mocks.hostSubscribe).not.toHaveBeenCalled();
    expect(mocks.hostRemoteTurnStart).not.toHaveBeenCalled();
  });
});
