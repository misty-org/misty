import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { invokeShortcutCommand } from "@/features/shortcuts";
import { useMessageNotices } from "@/shared/lib/message_notices";
import { useCollapsedSections } from "./collapsed_sections";

type Conversation = {
  id: string;
  title: string;
  voice?: boolean;
  unread_count?: number;
};

const world = vi.hoisted(() => ({
  place: "spaces" as "spaces" | "personal",
  space: { id: "team", name: "Team" } as { id: string; name: string; is_default?: boolean } | null,
  shared: [{ id: "team" }] as { id: string }[],
  allSpaces: [{ id: "team" }] as { id: string }[],
  spacesLoading: false,
  conversations: [] as Conversation[],
  channelsError: "",
  retry: vi.fn(),
  everyoneUnread: 0,
  voicePeople: {} as Record<string, string[]>,
  activeVoice: null as { spaceId: string; channelId: string } | null,
  speaking: [] as string[],
  join: vi.fn(),
  opened: [] as string[],
  agents: [] as { id: string; name: string; enabled: boolean; home?: string }[],
  chats: [] as { id: string; agentId?: string; messages: unknown[]; updatedAt: string }[],
  chatsLoading: false,
  chatsError: "",
  loadChats: vi.fn(async () => undefined),
  activeConversationId: "",
  create: vi.fn(),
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
    homeSpaceOf: (_account: string, agent: { home?: string }) => agent.home ?? "personal",
    useChatStatuses: () => ({}),
    useAgentAccountId: () => "me",
    useChatSectionsStore: loadable({}),
    useLessonStore: loadable({ lessons: {} }),
    useMistyStore: chatsStore,
    usePersonalAgentsStore: Object.assign(
      (select: (state: Record<string, unknown>) => unknown) => select({ agents: world.agents }),
      { getState: () => ({ load: async () => undefined }) },
    ),
    readDeviceState: async () => null,
    updateDeviceState: async () => undefined,
  };
});

vi.mock("@/features/direct", () => ({
  friendsRoute: "/friends",
  joinVoiceChannel: world.join,
  useActiveVoiceChannel: () => world.activeVoice,
  useCallSpeaking: () => world.speaking,
  voicePath: (space: string, channel: string) => `/spaces/${space}/voice/${channel}`,
}));

vi.mock("@/features/spaces", () => ({
  ChannelRowMenu: ({ children }: { children: ReactNode }) => <>{children}</>,
  conversationName: (conversation: Conversation) => conversation.title,
  conversationPath: (space: string, conversation: Conversation) =>
    `/spaces/${space}/social/misty?conversation=${conversation.id}`,
  GlobalCreateSpaceDialog: ({ children }: { children: (create: () => void) => ReactNode }) => (
    <>{children(world.create)}</>
  ),
  spaceChatPath: (space: string) => `/spaces/${space}/social/misty`,
  useSpaceEveryoneUnread: () => world.everyoneUnread,
  channelLayout: (conversations: Conversation[]) => ({
    loose: [],
    categories: [
      { category: { id: "channels", name: "Channels", default: true }, channels: conversations },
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
      loading: world.spacesLoading,
      error: null,
      membersBySpace: { team: [{ user_id: "ana", name: "Ana Lima" }] },
    }),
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

vi.mock("./PersonalSections", () => ({
  PersonalSections: ({ agents }: { agents?: ReactNode }) => (
    <section aria-label="Direct Messages">{agents}</section>
  ),
}));
vi.mock("./SidebarPlaces", () => ({ SidebarPlaces: () => <span>Places</span> }));
vi.mock("./SpaceSwitcher", () => ({
  SpacePictureMark: () => null,
  SpaceSwitchItems: () => null,
  SpaceSwitcher: () => null,
  useOtherSpacesMark: () => undefined,
}));
vi.mock("./place_store", () => ({
  usePlace: () => world.place,
  useSharedSpaces: () => world.shared,
}));
vi.mock("./JoinWithLink", () => ({ JoinWithLink: () => <span>Join with a link</span> }));
vi.mock("./SpaceInvitations", () => ({ SpaceInvitations: () => null }));
vi.mock("./SidebarAgentThreads", () => ({
  SidebarAgentThreads: ({
    agents,
    children,
  }: {
    agents: { id: string; name: string }[];
    children?: ReactNode;
  }) => <div data-testid="agents">{children ?? agents.map((agent) => agent.name).join(",")}</div>,
}));
vi.mock("./space_navigation", () => ({
  agentChatRoute: (agent: string) => `/agents?agent=${agent}`,
  openWorkspaceRoute: (route: string) => world.opened.push(route),
}));

const { SpaceNavigator } = await import("./SpaceNavigator");
const { useSearchDialog } = await import("./search/search_store");

function show() {
  return render(
    <TooltipProvider>
      <SpaceNavigator onOpen={vi.fn()} />
    </TooltipProvider>,
  );
}

const row = (name: RegExp) => screen.getByRole("button", { name });

beforeEach(() => {
  world.place = "spaces";
  world.space = { id: "team", name: "Team" };
  world.shared = [{ id: "team" }];
  world.allSpaces = [{ id: "team" }];
  world.spacesLoading = false;
  world.conversations = [];
  world.channelsError = "";
  world.everyoneUnread = 0;
  world.voicePeople = {};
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
  useCollapsedSections.setState({ value: [] } as never);
  useMessageNotices.setState({
    value: { direct: true, spaces: "mentions", sound: true, badge: true, muted: [] },
  });
  useSearchDialog.setState({ open: false });
});
afterEach(cleanup);

describe("a shared Space in the sidebar", () => {
  it("names the Space and lists everyone and its channels with their unread counts", () => {
    world.everyoneUnread = 4;
    world.conversations = [
      { id: "c1", title: "design", unread_count: 2 },
      { id: "c2", title: "random", unread_count: 7 },
    ];
    useMessageNotices.setState({
      value: { direct: true, spaces: "mentions", sound: true, badge: true, muted: ["team/c2"] },
    });
    show();
    expect(screen.getByRole("heading", { name: "Team" })).toBeTruthy();
    expect(screen.getByLabelText("4 unread")).toBeTruthy();
    expect(screen.getByLabelText("2 unread")).toBeTruthy();
    expect(screen.queryByLabelText("7 unread")).toBeNull();
    fireEvent.click(row(/everyone/));
    fireEvent.click(row(/design/));
    expect(world.opened).toEqual([
      "/spaces/team/social/misty",
      "/spaces/team/social/misty?conversation=c1",
    ]);
  });

  it("joins a voice channel and shows who is in it", () => {
    world.conversations = [{ id: "v1", title: "Lounge", voice: true }];
    world.voicePeople = { v1: ["ana", "stranger"] };
    show();
    fireEvent.click(row(/Lounge/));
    expect(world.opened).toEqual(["/spaces/team/voice/v1"]);
    expect(world.join).toHaveBeenCalledWith(
      { spaceId: "team", channelId: "v1", name: "Lounge" },
      "me",
    );
  });

  it("doesn't join again a voice channel the person is already in", () => {
    world.conversations = [{ id: "v1", title: "Lounge", voice: true }];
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

  it("lists the Space's own agents under its channels", () => {
    world.agents = [
      { id: "scout", name: "Scout", enabled: true, home: "team" },
      { id: "quill", name: "Quill", enabled: true },
    ];
    world.chats = [{ id: "x", agentId: "scout", messages: [{}], updatedAt: "2026-11-30" }];
    show();
    expect(screen.getByTestId("agents").textContent).toBe("Scout");
  });

  it("opens Search from its row", () => {
    show();
    fireEvent.click(row(/Search/));
    expect(useSearchDialog.getState().open).toBe(true);
  });

  it("opens Friends from its shortcut", () => {
    show();
    act(() => void invokeShortcutCommand("app.open_friends"));
    expect(world.opened).toEqual(["/friends"]);
  });
});

describe("the rest of the sidebar", () => {
  it("invites someone with no shared Space to make one", () => {
    world.shared = [];
    show();
    expect(screen.getByText("No Spaces yet")).toBeTruthy();
    expect(screen.getByText("Join with a link")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Create a Space" }));
    expect(world.create).toHaveBeenCalled();
  });

  it("shows Personal's direct messages, with agent rows while their chats load", () => {
    world.place = "personal";
    world.chatsLoading = true;
    show();
    expect(screen.getByRole("region", { name: "Direct Messages" })).toBeTruthy();
    expect(screen.getByTestId("agents").querySelector('[aria-hidden="true"]')).toBeTruthy();
  });

  it("offers to retry agent chats that couldn't load", async () => {
    world.place = "personal";
    world.chatsError = "Database locked";
    show();
    await act(async () => undefined);
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(world.loadChats).toHaveBeenCalledTimes(2);
  });

  it("holds the Space's place while the Spaces load", () => {
    world.space = null;
    world.spacesLoading = true;
    const { container } = show();
    expect(screen.queryByRole("heading")).toBeNull();
    expect(container.querySelectorAll('[aria-hidden="true"]').length).toBeGreaterThan(5);
  });
});
