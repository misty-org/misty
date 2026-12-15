import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider, type ActionBarItem } from "@misty/ui";
import type { SpaceChannelInfo } from "@/features/agents/spaces-gateway/spaces_gateway";
import type { AgentThreadRow } from "./thread_types";

const bar = vi.hoisted(() => ({ extra: [] as { id: string }[] }));

vi.mock("./AgentThreadConversation", () => ({
  AgentThreadConversation: (props: { composer?: () => React.ReactNode }) => (
    <div>{props.composer ? props.composer() : "Composer"}</div>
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
