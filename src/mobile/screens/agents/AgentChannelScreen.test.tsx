import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FormFactorProvider, TooltipProvider } from "@misty/ui";
import type { computerDevicesOf } from "@/features/account";
type AccountDeviceRow = ReturnType<typeof computerDevicesOf>[number];
import type { SpaceConversation } from "@/features/spaces";
import type { AgentProfile } from "@/shared/schemas";

const mocks = vi.hoisted(() => ({
  sendRealtimeMessage: vi.fn(() => true),
  onRealtimeMessage: vi.fn(() => () => {}),
  realtimeConnectionId: vi.fn(() => "conn-1"),
  threadList: vi.fn(),
  threadMessages: vi.fn(),
  threadQueue: vi.fn(),
  threadSend: vi.fn(),
  threadCreate: vi.fn(),
  threadUpdate: vi.fn(),
  threadRemove: vi.fn(),
  threadWithdrawQueued: vi.fn(),
  threadEditQueued: vi.fn(),
  threadRead: vi.fn(() => Promise.resolve({ read_seq: 1 })),
  spaceAgentsPut: vi.fn(),
  spaceRequest: vi.fn(() => Promise.resolve({ files: [] })),
  loadDevices: vi.fn(() => Promise.resolve([])),
  installRemoteControlRealtime: vi.fn(),
  loadSpaceMembers: vi.fn(() => Promise.resolve()),
}));

vi.mock("@/api/realtime/realtime_extras", async (original) => {
  const actual = await original<Record<string, unknown>>();
  return {
    ...actual,
    sendRealtimeMessage: mocks.sendRealtimeMessage,
    onRealtimeMessage: mocks.onRealtimeMessage,
    realtimeConnectionId: mocks.realtimeConnectionId,
  };
});

vi.mock("@/api/client/device_headers", () => ({
  readDeviceHeaders: vi.fn(() => Promise.resolve({})),
}));

vi.mock("@/features/account", async (original) => {
  const actual = await original<Record<string, unknown>>();
  return {
    ...actual,
    useAuth: () => ({ user: { id: "user-1", username: "alex" } }),
    useAccountAvatarUrl: () => undefined,
    installRemoteControlRealtime: mocks.installRemoteControlRealtime,
  };
});

vi.mock("@/features/agents", async (original) => {
  const actual = await original<Record<string, unknown>>();
  const threadAPI = actual.threadAPI as Record<string, unknown>;
  const spaceAgentsAPI = actual.spaceAgentsAPI as Record<string, unknown>;
  return {
    ...actual,
    AgentAvatar: ({ agent }: { agent?: { name?: string } }) => (
      <span data-testid="agent-avatar">{agent?.name ?? "Agent"}</span>
    ),
    threadAPI: {
      ...threadAPI,
      list: mocks.threadList,
      messages: mocks.threadMessages,
      queue: mocks.threadQueue,
      send: mocks.threadSend,
      create: mocks.threadCreate,
      update: mocks.threadUpdate,
      remove: mocks.threadRemove,
      withdrawQueued: mocks.threadWithdrawQueued,
      editQueued: mocks.threadEditQueued,
      read: mocks.threadRead,
    },
    spaceAgentsAPI: {
      ...spaceAgentsAPI,
      put: mocks.spaceAgentsPut,
    },
    spacesGateway: {
      get: () => ({
        spaceRequest: mocks.spaceRequest,
      }),
    },
  };
});

vi.mock("@/features/spaces", async (original) => {
  const actual = await original<Record<string, unknown>>();
  return {
    ...actual,
    AgentChannelClosed: ({ projectName }: { projectName?: string }) => (
      <div>Closed channel {projectName}</div>
    ),
    loadSpaceMembers: mocks.loadSpaceMembers,
  };
});

import { useRemoteDevicesStore } from "@/features/account";
import { useSpacesStore } from "@/features/spaces";
import { useMobileSpaceAgents } from "@/mobile/shell/space_agents";
import { AgentChannelScreen } from "./AgentChannelScreen";
import { useMobileAgentThreadsStore } from "./mobile_agent_threads";

const sampleAgent: AgentProfile = {
  id: "agent-1",
  owner_user_id: "user-1",
  name: "Scout",
  role: "Helper",
  description: "Helps with research",
  instructions: "Be concise",
  icon: "",
  avatar: {},
  engine: "claude",
  reasoning_effort: "",
  enabled: true,
  system_managed: false,
  space_id: "space-1",
  version: 1,
  created_at: "2026-12-01T00:00:00Z",
  updated_at: "2026-12-01T00:00:00Z",
};

const onlineMac: AccountDeviceRow = {
  id: "dev-mac",
  name: "MacBook Pro",
  platform: "macos",
  is_main: true,
  online: true,
  remote_control: true,
  last_seen_at: "2026-12-13T00:00:00Z",
};

const asleepMac: AccountDeviceRow = {
  id: "dev-studio",
  name: "Mac Studio",
  platform: "macos",
  is_main: false,
  online: false,
  remote_control: true,
  last_seen_at: "2026-12-12T00:00:00Z",
};

const mainThread = {
  id: "thread-main",
  space_id: "space-1",
  conversation_id: "chan-1",
  maker_user_id: "user-1",
  main: true,
  open: true,
  title: null,
  title_by: null,
  session_version: 1,
  last_seq: 2,
  read_seq: 2,
  lease_user_id: null,
  queued: 0,
  members: [],
  created_at: "2026-12-10T00:00:00Z",
  updated_at: "2026-12-13T00:00:00Z",
};

const secondThread = {
  ...mainThread,
  id: "thread-2",
  main: false,
  title: "Design review",
};

function makeConversation(patch: Partial<SpaceConversation> = {}): SpaceConversation {
  return {
    id: "chan-1",
    space_id: "space-1",
    kind: "agent",
    audience: "space",
    title: "Scout",
    agent_id: "agent-1",
    readable: true,
    created_at: "2026-12-01T00:00:00Z",
    permissions: ["messages.write", "channels.manage", "agents.approve"],
    ...patch,
  } as SpaceConversation;
}

function renderScreen(conversation = makeConversation()) {
  return render(
    <FormFactorProvider value="touch">
      <TooltipProvider shortcutHints={false}>
        <AgentChannelScreen conversation={conversation} />
      </TooltipProvider>
    </FormFactorProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  useMobileAgentThreadsStore.getState().reset();
  useMobileSpaceAgents.setState({
    bySpace: { "space-1": { agents: [sampleAgent] } },
  });
  useSpacesStore.setState({
    membersBySpace: {
      "space-1": [{ user_id: "user-1", name: "Alex" } as never],
    },
  });
  useRemoteDevicesStore.setState({
    devices: [onlineMac, asleepMac],
    activeHostId: "",
    loaded: true,
    error: "",
    load: mocks.loadDevices,
  });
  mocks.threadList.mockResolvedValue({ threads: [mainThread, secondThread] });
  mocks.threadMessages.mockResolvedValue({
    messages: [
      {
        id: "m1",
        seq: 1,
        thread_id: "thread-main",
        sender_user_id: "user-1",
        runner_user_id: null,
        kind: "person",
        reply_to: null,
        body: { v: 1, text: "Hello Scout" },
        created_at: "2026-12-13T00:00:00Z",
        edited_at: null,
        stopped_by: null,
      },
      {
        id: "m2",
        seq: 2,
        thread_id: "thread-main",
        sender_user_id: "user-1",
        runner_user_id: "user-1",
        kind: "agent",
        reply_to: "m1",
        body: {
          v: 2,
          invocationId: "inv-1",
          message: { role: "assistant", content: "Hi Alex, ready to help." },
          items: [
            {
              id: "item-1",
              threadId: "thread-main",
              turnId: "inv-1",
              ordinal: 1,
              status: "completed",
              type: "assistant_message",
              text: "Hi Alex, ready to help.",
              streaming: false,
            },
          ],
          liveSeq: 1,
          done: true,
        },
        created_at: "2026-12-13T00:00:05Z",
        edited_at: null,
        stopped_by: null,
      },
    ],
  });
  mocks.threadQueue.mockResolvedValue({ entries: [] });
  mocks.threadSend.mockResolvedValue({
    message: {
      id: "m3",
      seq: 3,
      thread_id: "thread-main",
      sender_user_id: "user-1",
      runner_user_id: null,
      kind: "person",
      reply_to: null,
      body: { v: 1, text: "Run tests" },
      created_at: "2026-12-13T00:01:00Z",
      edited_at: null,
      stopped_by: null,
    },
    lease: false,
  });
  mocks.threadCreate.mockResolvedValue({
    ...mainThread,
    id: "thread-3",
    main: false,
    title: "Release check",
  });
  mocks.threadWithdrawQueued.mockResolvedValue(undefined);
});

afterEach(() => {
  cleanup();
});

describe("AgentChannelScreen", () => {
  it("shows loading state while agent metadata is loading", () => {
    useMobileSpaceAgents.setState({ bySpace: {} });
    renderScreen();
    expect(screen.getByRole("status", { name: "Loading the agent" })).toBeTruthy();
  });

  it("shows AgentChannelClosed when conversation is not readable", () => {
    renderScreen(makeConversation({ readable: false, project_name: "Apollo" }));
    expect(screen.getByText("Closed channel Apollo")).toBeTruthy();
  });

  it("shows unavailable line in place of composer and preserves history when agent was removed", async () => {
    useMobileSpaceAgents.setState({ bySpace: { "space-1": { agents: [] } } });
    renderScreen(makeConversation({ agent_unavailable: "removed" }));
    expect(await screen.findByText("Hello Scout")).toBeTruthy();
    expect(screen.getByText("This channel's agent was removed, so it can't run here")).toBeTruthy();
    expect(screen.queryByRole("textbox")).toBeNull();
  });

  it("shows phone locked state when no online remote computer is available", () => {
    useRemoteDevicesStore.setState({
      devices: [asleepMac],
      loaded: true,
      error: "",
      load: mocks.loadDevices,
    });
    renderScreen();
    expect(screen.getByText("Send to a device with Claude Code to use this channel")).toBeTruthy();
    const chooseButtons = screen.getAllByRole("button", { name: "Choose remote device" });
    expect(chooseButtons.length).toBeGreaterThan(0);
    const refreshButton = screen.getByRole("button", { name: "Refresh devices" });
    const actionsRow = refreshButton.parentElement;
    expect(actionsRow?.className).toContain("flex-wrap");
    expect(actionsRow?.className).toContain("justify-center");
    expect(actionsRow?.className).toContain("min-w-0");
    expect(actionsRow?.className).toContain("max-w-full");
  });

  it("shows project lock when user is not a member of the agent project", () => {
    renderScreen(makeConversation({ project_member: false, project_name: "Core Ops" }));
    expect(screen.getByText("You need to be added to Core Ops to use this channel")).toBeTruthy();
  });

  it("opens remote host picker sheet and lets the user switch hosts", async () => {
    renderScreen();
    await screen.findByText("Hello Scout");
    fireEvent.click(screen.getByRole("button", { name: "Choose remote device" }));
    expect(await screen.findByText("Remote execution host")).toBeTruthy();
    fireEvent.click(screen.getByText("Mac Studio (Asleep)"));
    expect(screen.getByText("Mac Studio is asleep")).toBeTruthy();
    const input = await screen.findByRole("textbox", { name: "Message Scout" });
    fireEvent.change(input, { target: { value: "On the Studio" } });
    fireEvent.keyDown(input, { key: "Enter", isComposing: true });
    expect(mocks.threadSend).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));
    await waitFor(() =>
      expect(mocks.threadSend).toHaveBeenCalledWith(
        "space-1",
        "chan-1",
        "thread-main",
        expect.objectContaining({ target_device_id: "dev-studio" }),
      ),
    );
  });

  it("switches threads from the thread switcher sheet", async () => {
    renderScreen();
    await screen.findByText("Hello Scout");
    const input = () =>
      screen.getByRole("textbox", { name: "Message Scout" }) as HTMLTextAreaElement;
    fireEvent.change(input(), { target: { value: "Draft for main" } });
    fireEvent.click(screen.getByRole("button", { name: "Threads" }));
    expect(await screen.findByText("Design review")).toBeTruthy();
    fireEvent.click(screen.getByText("Design review"));
    await waitFor(() => {
      expect(mocks.threadMessages).toHaveBeenCalledWith(
        "space-1",
        "chan-1",
        "thread-2",
        undefined,
        50,
      );
    });
    await waitFor(() => expect(input().value).toBe(""));
    fireEvent.click(screen.getByRole("button", { name: "Threads" }));
    fireEvent.click(await screen.findByText("Main"));
    await waitFor(() => expect(input().value).toBe("Draft for main"));
    expect(mocks.threadSend).not.toHaveBeenCalled();
  });

  it("keeps an oversized mobile prompt editable and blocks submission", async () => {
    renderScreen();
    const input = await screen.findByRole("textbox", { name: "Message Scout" });
    fireEvent.change(input, { target: { value: "é".repeat(33000) } });
    expect(screen.getByRole("alert").textContent).toContain("64 KiB");
    fireEvent.keyDown(input, { key: "Enter" });
    expect(mocks.threadSend).not.toHaveBeenCalled();
  });

  it("sends a message from the composer", async () => {
    renderScreen();
    await screen.findByText("Hello Scout");
    const input = screen.getByRole("textbox", { name: "Message Scout" });
    fireEvent.change(input, { target: { value: "Run tests" } });
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));
    await waitFor(() => {
      expect(mocks.threadSend).toHaveBeenCalledWith(
        "space-1",
        "chan-1",
        "thread-main",
        expect.objectContaining({
          body: { v: 1, text: "Run tests" },
        }),
      );
    });
  });

  it("answers a live approval card and stops a running turn", async () => {
    mocks.threadList.mockResolvedValue({
      threads: [{ ...mainThread, lease_user_id: "user-1" }],
    });
    renderScreen();
    await screen.findByText("Hello Scout");

    useMobileAgentThreadsStore.setState((state) => {
      const current = state.threads["thread-main"];
      if (!current) return state;
      return {
        threads: {
          ...state.threads,
          "thread-main": {
            ...current,
            live: {
              "turn-1": {
                nonce: "turn-1",
                invocationId: "inv-live",
                userId: "user-1",
                seq: 1,
                order: ["appr-1"],
                items: {
                  "appr-1": {
                    id: "appr-1",
                    threadId: "thread-main",
                    turnId: "inv-live",
                    ordinal: 1,
                    status: "waiting",
                    type: "approval_request",
                    requestId: "req-1",
                    kind: "command",
                    prompt: "Run npm test?",
                    options: [],
                  },
                },
                text: "",
                stopRequested: false,
              },
            },
          },
        },
      };
    });

    expect(await screen.findByText("Run npm test?")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Allow once" }));
    expect(mocks.sendRealtimeMessage).toHaveBeenCalledWith({
      type: "agent_answer",
      thread_id: "thread-main",
      request_id: "req-1",
      decision: { decision: "allow_once" },
    });

    fireEvent.click(screen.getByRole("button", { name: "Stop turn" }));
    expect(mocks.sendRealtimeMessage).toHaveBeenCalledWith({
      type: "agent_stop",
      thread_id: "thread-main",
    });
  });

  it("displays queued messages and withdraws one", async () => {
    mocks.threadQueue.mockResolvedValue({
      entries: [
        {
          id: "q-1",
          thread_id: "thread-main",
          sender_user_id: "user-1",
          position: 1,
          body: { v: 1, text: "Next follow-up" },
          client_nonce: "n-1",
          created_at: "2026-12-13T00:02:00Z",
          edited_at: null,
        },
      ],
    });
    renderScreen();
    expect(await screen.findByText("Next follow-up")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Withdraw queued message" }));
    await waitFor(() => {
      expect(mocks.threadWithdrawQueued).toHaveBeenCalledWith(
        "space-1",
        "chan-1",
        "thread-main",
        "q-1",
      );
    });
  });
});
