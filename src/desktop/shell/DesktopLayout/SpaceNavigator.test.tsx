import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { useMessageNotices } from "@/shared/lib/message_notices";

type Conversation = {
  id: string;
  title: string;
  kind: "text" | "voice" | "agent";
  audience?: "space" | "single" | "direct";
  agent_id?: string;
  readable?: boolean;
  is_orchestrator?: boolean;
  unread_count?: number;
};

const world = vi.hoisted(() => ({
  space: { id: "team", name: "Team" } as { id: string; name: string } | null,
  allSpaces: [{ id: "team" }] as { id: string }[],
  spacesLoading: false,
  conversations: [] as Conversation[],
  channelsError: "",
  retry: vi.fn(),
  needsSecondFactor: false,
  turnOnSecondFactor: vi.fn(),
  everyoneUnread: 0,
  deleteVoice: new Map<string, () => void>(),
  voicePeople: {} as Record<string, string[]>,
  activeVoice: null as { spaceId: string; channelId: string } | null,
  speaking: [] as string[],
  join: vi.fn(),
  opened: [] as string[],
  agents: [] as {
    id: string;
    name: string;
    enabled: boolean;
    space_id: string;
    updated_at: string;
  }[],
  chats: [] as { id: string; agentId?: string; messages: unknown[]; updatedAt: string }[],
  chatsLoading: false,
  chatsError: "",
  loadChats: vi.fn(async () => undefined),
  activeConversationId: "",
  create: vi.fn(),
  route: "/spaces/team/social/misty",
}));

vi.mock("@/features/app-windows", () => ({
  dockLeaves: () => [
    { id: "pane", activeViewId: "view", views: [{ id: "view", route: world.route }] },
  ],
  useWorkspaceStore: (select: (state: Record<string, unknown>) => unknown) =>
    select({ layout: { root: "root", focusedPaneId: "pane" } }),
}));

vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: { id: "me" }, sessionExpired: false }),
}));

vi.mock("@/features/agents", () => {
  const chatsStore = Object.assign(
    (select: (state: Record<string, unknown>) => unknown) =>
      select({
        conversations: world.chats,
        conversationsLoading: world.chatsLoading,
        conversationsError: world.chatsError,
        activeConversationId: world.activeConversationId,
      }),
    {
      getState: () => ({ setAccount: () => undefined, loadConversations: world.loadChats }),
    },
  );
  const loadable = (state: Record<string, unknown>) =>
    Object.assign((select: (value: Record<string, unknown>) => unknown) => select(state), {
      getState: () => ({ ...state, load: async () => undefined }),
    });
  return {
    agentThreadPath: (space: string, conversation: string, thread?: string) =>
      thread
        ? `/spaces/${space}/social/misty?conversation=${conversation}&thread=${thread}`
        : `/spaces/${space}/social/misty?conversation=${conversation}`,
    NewThreadDialog: () => null,
    placeChatsWithoutSpace: () => undefined,
    useChatStatuses: () => ({}),
    useAgentAccountId: () => "me",
    useChatSectionsStore: loadable({}),
    useMistyStore: chatsStore,
    usePersonalAgentsStore: Object.assign(
      (select: (state: Record<string, unknown>) => unknown) => select({ agents: world.agents }),
      { getState: () => ({ load: async () => undefined }) },
    ),
    readDeviceState: async () => null,
    updateDeviceState: async () => undefined,
  };
});

vi.mock("@/features/voice", () => ({
  joinVoiceChannel: world.join,
  useActiveVoiceChannel: () => world.activeVoice,
  useCallSpeaking: () => world.speaking,
  voicePath: (space: string, channel: string) => `/spaces/${space}/voice/${channel}`,
}));

vi.mock("@/features/spaces", () => ({
  channelAudience: (conversation: Conversation) => conversation.audience ?? "space",
  ChannelRowMenu: ({
    children,
    conversation,
    onDeleted,
  }: {
    children: ReactNode;
    conversation?: Conversation;
    onDeleted?: () => void;
  }) => {
    if (conversation?.kind === "voice" && onDeleted)
      world.deleteVoice.set(conversation.id, onDeleted);
    return <>{children}</>;
  },
  conversationName: (conversation: Conversation) => conversation.title,
  conversationPath: (space: string, conversation: Conversation) =>
    `/spaces/${space}/social/misty?conversation=${conversation.id}`,
  GlobalCreateSpaceDialog: ({ children }: { children: (create: () => void) => ReactNode }) => (
    <>{children(world.create)}</>
  ),
  spaceChatPath: (space: string) => `/spaces/${space}/social/misty`,
  SpaceInvitations: () => null,
  useSpaceEveryoneUnread: () => world.everyoneUnread,
  channelLayout: (conversations: Conversation[]) => ({
    loose: [],
    categories: [
      {
        category: { id: "channels", name: "Channels", default: true },
        channels: conversations,
      },
    ],
  }),
  ChannelCategoryList: ({
    layout,
    slots,
    row,
  }: {
    layout: {
      categories: { category: { id: string; default: boolean }; channels: Conversation[] }[];
    };
    slots?: (category: { id: string; default: boolean }) => {
      before?: ReactNode;
      after?: ReactNode;
    };
    row: (conversation: Conversation) => ReactNode;
  }) => (
    <>
      {layout.categories.map(({ category, channels }) => (
        <section key={category.id}>
          {slots?.(category).before}
          {channels.map(row)}
          {slots?.(category).after}
        </section>
      ))}
    </>
  ),
  ChannelHeadingTools: () => null,
  ChannelList: ({
    channels,
    row,
  }: {
    channels: Conversation[];
    row: (conversation: Conversation) => ReactNode;
  }) => <>{channels.map(row)}</>,
  SpaceSelector: ({ space }: { space: { name: string } }) => <h2>{space.name}</h2>,
  useSpacesStore: (select: (state: Record<string, unknown>) => unknown) =>
    select({
      spaces: world.allSpaces,
      snapshotReady: true,
      loading: world.spacesLoading,
      error: null,
      membersBySpace: { team: [{ user_id: "ana", name: "Ana Lima" }] },
    }),
  useSpaceThreads: () => [],
  useBlockedBySecondFactor: () => world.needsSecondFactor,
  turnOnSecondFactor: { label: "Turn on", onSelect: world.turnOnSecondFactor },
  SidebarTextThreads: () => null,
  spacesAPI: {},
  useSpaceConversations: () => ({
    conversations: world.conversations,
    categories: [],
    error: world.channelsError,
    retry: world.retry,
  }),
  useVoicePresence: (select: (state: Record<string, unknown>) => unknown) =>
    select({ bySpace: { team: world.voicePeople } }),
  useWindowSpace: () => world.space,
  watchVoicePresence: () => () => undefined,
}));

vi.mock("./SidebarAgentChannel", () => ({
  SidebarAgentChannel: ({
    conversation,
    agent,
    onOpen,
    onOpenClosed,
  }: {
    conversation: Conversation;
    agent?: { name: string };
    onOpen(threadId?: string): void;
    onOpenClosed(): void;
  }) => (
    <button
      type="button"
      data-face={agent?.name ?? ""}
      onClick={() => (conversation.readable && conversation.agent_id ? onOpen() : onOpenClosed())}
    >
      {conversation.title}
    </button>
  ),
}));
vi.mock("./SidebarDirectChannel", () => ({
  SidebarDirectChannel: ({
    conversation,
    onOpen,
  }: {
    conversation: Conversation;
    onOpen(): void;
  }) => (
    <button type="button" data-direct="" onClick={onOpen}>
      {conversation.title}
    </button>
  ),
}));
vi.mock("./SidebarPlaces", () => ({ SidebarPlaces: () => <span>Places</span> }));
vi.mock("./SpaceSwitcher", () => ({
  SpaceSwitcher: () => null,
}));
vi.mock("./ModeSidebar", () => ({
  WorkbenchViews: ({ sessionsNotice }: { sessionsNotice?: ReactNode }) => (
    <nav aria-label="Workbench">{sessionsNotice}</nav>
  ),
}));
vi.mock("./space_navigation", () => ({
  openSidebarRoute: vi.fn((route: string) => world.opened.push(route)),
}));

const { SpaceNavigator } = await import("./SpaceNavigator");

function show(mode?: "humans" | "workbench") {
  return render(
    <TooltipProvider>
      <SpaceNavigator mode={mode} onOpen={vi.fn()} />
    </TooltipProvider>,
  );
}

const row = (name: RegExp) => screen.getByRole("button", { name });

beforeEach(() => {
  world.space = { id: "team", name: "Team" };
  world.allSpaces = [{ id: "team" }];
  world.spacesLoading = false;
  world.conversations = [];
  world.channelsError = "";
  world.needsSecondFactor = false;
  world.turnOnSecondFactor.mockClear();
  world.everyoneUnread = 0;
  world.voicePeople = {};
  world.deleteVoice.clear();
  world.activeVoice = null;
  world.speaking = [];
  world.opened.length = 0;
  world.agents = [];
  world.chats = [];
  world.chatsLoading = false;
  world.chatsError = "";
  world.join.mockClear();
  world.retry.mockClear();
  world.loadChats.mockClear();
  world.route = "/spaces/team/social/misty";
  useMessageNotices.setState({
    value: { spaces: "mentions", sound: true, badge: true, muted: [] },
  });
});
afterEach(cleanup);

describe("a Space in the sidebar", () => {
  it("omits Inbox from the Space header", () => {
    show();
    expect(screen.queryByRole("button", { name: "Inbox" })).toBeNull();
  });

  it("lists a direct chat among the channels and opens it like a text channel", () => {
    world.conversations = [
      { id: "d1", title: "Ana Lima", kind: "text", audience: "direct", unread_count: 1 },
    ];
    show();
    const direct = row(/Ana Lima/);
    expect(direct.hasAttribute("data-direct")).toBe(true);
    fireEvent.click(direct);
    expect(world.opened).toEqual(["/spaces/team/social/misty?conversation=d1"]);
  });

  it("names the Space and lists general and its channels with their unread counts", () => {
    world.everyoneUnread = 4;
    world.conversations = [
      { id: "c1", title: "design", kind: "text", unread_count: 2 },
      { id: "c2", title: "random", kind: "text", unread_count: 7 },
    ];
    useMessageNotices.setState({
      value: { spaces: "mentions", sound: true, badge: true, muted: ["team/c2"] },
    });
    show();
    expect(screen.getByRole("heading", { name: "Team" })).toBeTruthy();
    expect(screen.getByLabelText("4 unread")).toBeTruthy();
    expect(screen.getByLabelText("2 unread")).toBeTruthy();
    expect(screen.queryByLabelText("7 unread")).toBeNull();
    fireEvent.click(row(/general/));
    fireEvent.click(row(/design/));
    expect(world.opened).toEqual([
      "/spaces/team/social/misty",
      "/spaces/team/social/misty?conversation=c1",
    ]);
  });

  it("opens a voice channel's lobby without joining it", () => {
    world.conversations = [{ id: "v1", title: "Lounge", kind: "voice" }];
    world.voicePeople = { v1: ["ana", "stranger"] };
    show();
    fireEvent.click(row(/Lounge/));
    expect(world.opened).toEqual(["/spaces/team/voice/v1"]);
    expect(world.join).not.toHaveBeenCalled();
  });

  it("doesn't join again a voice channel the person is already in", () => {
    world.conversations = [{ id: "v1", title: "Lounge", kind: "voice" }];
    world.activeVoice = { spaceId: "team", channelId: "v1" };
    world.voicePeople = { v1: ["ana"] };
    world.speaking = ["ana"];
    show();
    fireEvent.click(row(/Lounge/));
    expect(world.join).not.toHaveBeenCalled();
  });

  it("offers to retry channels that couldn't load", () => {
    world.channelsError = "Server unreachable";
    show();
    expect(screen.getByText("Channels couldn't load")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(world.retry).toHaveBeenCalled();
  });

  it("keeps local Workbench navigation usable when channel loading fails", () => {
    world.channelsError = "Server unreachable";
    show("workbench");
    const local = screen.getByRole("navigation", { name: "Workbench" });
    const retry = screen.getByRole("button", { name: "Try again" });
    expect(local.contains(retry)).toBe(true);
    fireEvent.click(retry);
    expect(world.retry).toHaveBeenCalled();
  });

  it("keeps Workbench behind the Space's second factor gate", () => {
    world.channelsError = "Forbidden";
    world.needsSecondFactor = true;
    show("workbench");
    expect(screen.queryByRole("navigation", { name: "Workbench" })).toBeNull();
    expect(screen.getByText("Team asks for two-factor authentication")).toBeTruthy();
  });

  it("shows text, voice, and agent channels in Chat mode", () => {
    world.conversations = [
      { id: "c1", title: "design", kind: "text" },
      { id: "v1", title: "Lounge", kind: "voice" },
      { id: "a1", title: "research", kind: "agent" },
    ];
    show("humans");
    expect(row(/design/)).toBeTruthy();
    expect(row(/Lounge/)).toBeTruthy();
    expect(row(/research/)).toBeTruthy();
  });

  it("says a Space that asks for two-factor won't open until the person turns it on", () => {
    world.channelsError = "Forbidden";
    world.needsSecondFactor = true;
    show();
    expect(screen.getByText("Team asks for two-factor authentication")).toBeTruthy();
    expect(screen.queryByText("Channels couldn't load")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Turn on" }));
    expect(world.turnOnSecondFactor).toHaveBeenCalled();
  });

  it("lists agent channels among the channels, with no Agents group, and opens the agent's chat", () => {
    world.agents = [
      { id: "scout", name: "Scout", enabled: true, space_id: "team", updated_at: "2026-11-30" },
    ];
    world.conversations = [
      { id: "a1", title: "launch-scout", kind: "agent", agent_id: "scout", readable: true },
    ];
    show();
    expect(screen.queryByRole("region", { name: "Agents" })).toBeNull();
    expect(row(/launch-scout/).getAttribute("data-face")).toBe("Scout");
    fireEvent.click(row(/launch-scout/));
    expect(world.opened).toEqual(["/spaces/team/social/misty?conversation=a1"]);
  });

  it("opens an agent channel the person can't read only to say who can", () => {
    world.conversations = [
      { id: "a2", title: "research", kind: "agent", agent_id: "quill", readable: false },
    ];
    show();
    fireEvent.click(row(/research/));
    expect(world.opened).toEqual(["/spaces/team/social/misty?conversation=a2"]);
  });

  it("opens main through the regular agent channel row", () => {
    world.conversations = [
      {
        id: "a1",
        title: "main",
        kind: "agent",
        agent_id: "main-1",
        readable: true,
        is_orchestrator: true,
      },
    ];
    show();
    expect(screen.queryByText("AI chat")).toBeNull();
    const main = row(/^main$/);
    expect(main.closest("section")).toBe(row(/general/).closest("section"));
    fireEvent.click(main);
    expect(world.opened).toEqual(["/spaces/team/social/misty?conversation=a1"]);
  });

  it.each(["/new", ""])("keeps the Space navigable at %s", (route) => {
    world.route = route;
    show();
    expect(screen.getByText("Places")).toBeTruthy();
    fireEvent.click(row(/general/));
    expect(world.opened).toEqual(["/spaces/team/social/misty"]);
  });
});

describe("the rest of the sidebar", () => {
  it("keeps only the places for someone with no Space", () => {
    world.allSpaces = [];
    world.space = null;
    show();
    expect(screen.getByText("Places")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Inbox" })).toBeNull();
    expect(screen.queryByText("No Spaces yet")).toBeNull();
    expect(screen.queryByRole("button", { name: "New Space" })).toBeNull();
  });

  it("holds the Space's place while the Spaces load", () => {
    world.space = null;
    world.spacesLoading = true;
    show();
    expect(screen.queryByRole("heading")).toBeNull();
    expect(screen.getByRole("status", { name: "Loading Spaces" })).toBeTruthy();
  });
});

it("shows the selected voice lobby without making the connected call a second selection", () => {
  world.route = "/spaces/team/voice/lounge";
  world.conversations = [
    { id: "lounge", title: "Lounge", kind: "voice" },
    { id: "other", title: "Other", kind: "voice" },
  ];
  world.activeVoice = { spaceId: "team", channelId: "other" };
  show("humans");
  expect(row(/Lounge/).getAttribute("aria-current")).toBe("page");
  expect(row(/Other/).getAttribute("aria-current")).toBeNull();
  expect(world.join).not.toHaveBeenCalled();
});

it("leaves the selected lobby for Everyone only when that voice channel was deleted", () => {
  world.route = "/spaces/team/voice/lounge";
  world.conversations = [
    { id: "lounge", title: "Lounge", kind: "voice" },
    { id: "other", title: "Other", kind: "voice" },
  ];
  show("humans");
  world.deleteVoice.get("other")!();
  expect(world.opened).toEqual([]);
  world.deleteVoice.get("lounge")!();
  expect(world.opened).toEqual(["/spaces/team/social/misty"]);
  expect(world.join).not.toHaveBeenCalled();
});
