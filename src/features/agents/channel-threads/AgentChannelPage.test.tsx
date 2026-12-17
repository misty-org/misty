import { dispatchShortcutEvent } from "@/features/shortcuts";
import { threadAPI } from "./thread_api";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider, type ActionBarItem } from "@misty/ui";
import type { SpaceChannelInfo } from "@/features/agents/spaces-gateway/spaces_gateway";
import type { AgentThreadRow } from "./thread_types";

const bar = vi.hoisted(() => ({
  desktop: false,
  generation: 1,
  extra: [] as { id: string; onSelect?: () => void }[],
}));
vi.mock("@/shared/platform/tauri", async (original) => ({
  ...(await original<object>()),
  hasTauriInternals: () => bar.desktop,
}));
vi.mock("./thread_route", () => ({
  agentThreadPath: (space: string, channel: string, thread: string) =>
    "/" + space + "/" + channel + "/" + thread,
}));
vi.mock("./GuestLinksController", () => ({
  GuestLinksController: ({ target }: { target: { threadId: string } }) => (
    <span>Guest controls for {target.threadId}</span>
  ),
}));

vi.mock("./AgentThreadConversation", () => ({
  AgentThreadConversation: (props: {
    guestChannel?: SpaceChannelInfo;
    composer?: () => React.ReactNode;
    onAskInSideChat?: (text: string) => boolean;
  }) => (
    <div>
      {props.composer ? props.composer() : "Composer"}
      {props.guestChannel && <span>Guest review for {props.guestChannel.id}</span>}
      {props.onAskInSideChat && <span>Ask in side chat</span>}
    </div>
  ),
}));
vi.mock("./ChannelSideViews", () => ({ useChannelColumn: () => null }));
vi.mock("./thread_store", async (original) => ({
  ...(await original<object>()),
  loadChannel: vi.fn(() => Promise.resolve()),
}));
vi.mock("@/features/agents/channel-lock/ChannelLock", () => ({ ChannelLock: () => null }));
vi.mock("@/features/agents/context-panel/ChatSidePanel", () => ({
  ChatSidePanel: () => <div>Side panel</div>,
  ChatSidePanelHeader: () => null,
}));
vi.mock("@/features/agents/context-panel/ChatActivity", () => ({
  ChatActivity: () => <div>Activity panel</div>,
}));
vi.mock("@/features/agents/context-panel/ChatDialogs", () => ({
  ChatDialogs: () => <div>Chat dialogs</div>,
}));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", async (original) => ({
  ...(await original<object>()),
  useSpaceMembers: () => [],
  useSpaceInfo: () => ({ id: "team", is_personal: false }),
}));

import { useUserStore } from "@/features/account/core";
import { useMessageNotices } from "@/shared/lib/message_notices";
import { spaceChatParts } from "@/features/agents/spaces-gateway/space_chat_parts";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { useSidePanel } from "@/features/agents/context-panel/side_panel_store";
import { standInAgent } from "@/features/agents/channel-lock/AgentUnavailableLine";
import { useThreadStore } from "./thread_store";
import AgentChannelPage from "./AgentChannelPage";

const item = (id: string): ActionBarItem => ({ id, label: id, icon: () => null }) as never;

spaceChatParts.provide({
  ChatSearchBox: () => null,
  chatBarActions: (parts: { extra?: ActionBarItem[] }) => {
    bar.extra = parts.extra ?? [];
    return [];
  },
  chatThreadsItem: () => item("threads"),
  chatMuteItem: () => item("mute"),
  chatPinnedItem: () => item("pinned"),
  chatMembersItem: () => item("members"),
} as never);

const main: AgentThreadRow = {
  id: "main",
  space_id: "team",
  conversation_id: "scout",
  maker_user_id: "me",
  main: true,
  open: true,
  title: null,
  title_by: null,
  session_version: 0,
  last_seq: 0,
  read_seq: 0,
  lease_user_id: null,
  queued: 0,
  members: [],
  created_at: "2026-12-01",
  updated_at: "2026-12-01",
};

const channel = (patch: Partial<SpaceChannelInfo>) =>
  ({
    id: "scout",
    kind: "agent",
    audience: "single",
    title: "Scout and me",
    readable: true,
    agent_id: "scout-agent",
    project_id: null,
    created_at: "2026-12-01",
    updated_at: "2026-12-01",
    permissions: ["messages.read", "messages.write", "channels.manage"],
    ...patch,
  }) as SpaceChannelInfo;

function show(info: SpaceChannelInfo) {
  render(
    <MemoryRouter>
      <TooltipProvider>
        <AgentChannelPage spaceId="team" channel={info} />
      </TooltipProvider>
    </MemoryRouter>,
  );
}

beforeEach(() => {
  bar.desktop = false;
  bar.extra = [];
  useUserStore.setState({ me: { id: "me", username: "Me" }, accountId: "me" } as never);
  useMessageNotices.setState({
    value: { spaces: "mentions", sound: true, badge: true, muted: [] },
  });
  usePersonalAgentsStore.setState({
    agents: [{ ...standInAgent("team", channel({})), id: "scout-agent", name: "Scout" }],
    loading: false,
    accountId: "me",
  } as never);
  useThreadStore.setState({
    channels: {
      scout: {
        place: { spaceId: "team", channelId: "scout", projectId: "", agentId: "scout-agent" },
        threads: [main],
        titles: {},
        loaded: true,
      },
    },
  } as never);
  useSidePanel.setState({ activity: true, panelOpen: true, parked: false, panes: ["files"] });
});

afterEach(cleanup);

describe("AgentChannelPage", () => {
  it("mounts guest review only for the active desktop's writable shared channel", () => {
    const shared = channel({ space_id: "team", audience: "space" });
    const agents = usePersonalAgentsStore
      .getState()
      .agents.map((agent) => ({ ...agent, enabled: true }));
    usePersonalAgentsStore.setState({ agents });
    show(shared);
    expect(screen.queryByText("Guest review for scout")).toBeNull();
    bar.desktop = true;
    cleanup();
    show(shared);
    expect(screen.getByText("Guest review for scout")).toBeTruthy();
    for (const patch of [{ audience: "single" as const }, { permissions: ["messages.read"] }]) {
      cleanup();
      show({ ...shared, ...patch });
      expect(screen.queryByText("Guest review for scout")).toBeNull();
    }
  });
  it("opens guest controls on the current shared desktop thread only", () => {
    const shared = channel({ space_id: "team", audience: "space" });
    show(shared);
    expect(bar.extra.some((entry) => entry.id === "guest-links")).toBe(false);
    cleanup();
    bar.desktop = true;
    show(shared);
    const action = bar.extra.find((entry) => entry.id === "guest-links");
    expect(action?.onSelect).toBeTruthy();
    act(() => action?.onSelect?.());
    expect(screen.getByText("Guest controls for main")).toBeTruthy();
    cleanup();
    show({ ...shared, audience: "single" });
    expect(bar.extra.some((entry) => entry.id === "guest-links")).toBe(false);
  });
  it("only offers selection to side chat for verified single-user destinations", () => {
    const agent = {
      ...standInAgent("team", channel({})),
      id: "scout-agent",
      enabled: true,
      owner_user_id: "me",
    };
    usePersonalAgentsStore.setState({ agents: [agent] });
    const info = channel({
      space_id: "team",
      created_by_user_id: "me",
      participants: [{ user_id: "me" }],
    });
    show(info);
    expect(screen.getByText("Ask in side chat")).toBeTruthy();
    cleanup();
    show({ ...info, audience: "space" });
    expect(screen.queryByText("Ask in side chat")).toBeNull();
    cleanup();
    show({ ...info, permissions: ["messages.read"] });
    expect(screen.queryByText("Ask in side chat")).toBeNull();
  });

  it("gives a channel whose agent runs its Activity, tools and side panel", () => {
    useSidePanel.setState({ activity: true, panelOpen: false, parked: false, panes: [] });
    show(channel({}));
    expect(bar.extra.map((entry) => entry.id)).toEqual(["activity", "tools"]);
    expect(screen.getByText("Activity panel")).toBeTruthy();
    expect(screen.getByText("Chat dialogs")).toBeTruthy();
    expect(screen.getByText("Composer")).toBeTruthy();
  });

  it("leaves a single whose agent was removed its quiet line and no tools", () => {
    show(channel({ agent_id: null, agent_unavailable: "removed" }));
    expect(screen.getByText("This channel's agent was removed, so it can't run here")).toBeTruthy();
    expect(bar.extra).toEqual([]);
    expect(screen.queryByText("Activity panel")).toBeNull();
    expect(screen.queryByText("Side panel")).toBeNull();
    expect(screen.queryByText("Chat dialogs")).toBeNull();
  });

  it("leaves a single whose agent went private no tools to reach someone else's agent with", () => {
    usePersonalAgentsStore.setState({ agents: [] } as never);
    show(channel({ agent_unavailable: "private" }));
    expect(
      screen.getByText("This channel's agent is private now, so it can't run here"),
    ).toBeTruthy();
    expect(bar.extra).toEqual([]);
    expect(screen.queryByText("Activity panel")).toBeNull();
    expect(screen.queryByText("Side panel")).toBeNull();
    expect(screen.queryByText("Chat dialogs")).toBeNull();
  });
});

vi.mock("@/shared/shortcuts/bindings", async (original) => ({
  ...(await original<object>()),
  detectShortcutPlatform: () => "macos",
}));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPIAccountId: () => "me",
  readAPISessionGeneration: () => bar.generation,
}));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  currentProfile: () => ({ id: "work" }),
  spaceWindow: () => ({ spaceId: "team" }),
  useWorkspaceViewShown: () => true,
}));
it.each(["ready", "stale", "read-only"])(
  "opens a reviewed new thread only in the focused and writable channel (%s)",
  async (status) => {
    bar.desktop = true;
    bar.generation = 1;
    const request = vi
      .spyOn(threadAPI, "create")
      .mockResolvedValue({ ...main, id: "second", main: false });
    usePersonalAgentsStore.setState((state) => ({
      agents: state.agents.map((agent) => ({ ...agent, enabled: true })),
    }));
    useThreadStore.setState((state) => ({
      channels: {
        scout: { ...state.channels.scout, referenceSession: { accountId: "me", generation: 1 } },
      },
    }));
    const dispatch = (event: KeyboardEvent) => dispatchShortcutEvent(event);
    window.addEventListener("keydown", dispatch, true);
    try {
      show(channel(status === "read-only" ? { permissions: ["messages.read"] } : {}));
      const field = screen.getByText("Composer");
      const frame = field.closest<HTMLElement>(".agents-chat")!;
      frame.getClientRects = () => [new DOMRect(0, 0, 300, 400)] as unknown as DOMRectList;
      field.tabIndex = 0;
      field.focus();
      const press = (extra: KeyboardEventInit = {}) =>
        fireEvent.keyDown(field, {
          key: "N",
          code: "KeyN",
          metaKey: true,
          altKey: true,
          shiftKey: true,
          ...extra,
        });
      press({ repeat: true });
      press({ isComposing: true });
      expect(screen.queryByRole("dialog")).toBeNull();
      press();
      if (status === "read-only") {
        expect(screen.queryByRole("dialog")).toBeNull();
        expect(request).not.toHaveBeenCalled();
        return;
      }
      const input = await screen.findByRole("textbox", { name: "Name" });
      fireEvent.change(input, { target: { value: "Review" } });
      fireEvent.keyDown(input, { key: "Enter", isComposing: true });
      expect(request).not.toHaveBeenCalled();
      if (status === "stale") bar.generation++;
      fireEvent.click(screen.getByRole("button", { name: "Create" }));
      if (status === "stale") {
        await screen.findByText(/This channel changed/);
        expect(request).not.toHaveBeenCalled();
      } else {
        await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
        expect(request).toHaveBeenCalledExactlyOnceWith("team", "scout", {
          open: true,
          title: "Review",
        });
      }
    } finally {
      window.removeEventListener("keydown", dispatch, true);
      request.mockRestore();
    }
  },
);
