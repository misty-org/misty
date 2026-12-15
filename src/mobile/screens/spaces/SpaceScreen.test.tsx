import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Space, SpaceConversation, SpaceThread } from "@/features/spaces";

const nav = vi.hoisted(() => ({
  openMobilePlace: vi.fn(),
  setTab: vi.fn(),
  setActiveSpace: vi.fn(),
}));

const mocks = vi.hoisted(() => ({
  spaces: [] as Space[],
  referenceOnly: false,
  conversations: [] as SpaceConversation[],
  categories: [] as { id: string; name: string; default?: boolean }[],
  error: null as string | null,
  retry: vi.fn(),
  upsert: vi.fn(),
  remove: vi.fn(),
  upsertCategory: vi.fn(),
  removeCategory: vi.fn(),
  reload: vi.fn().mockResolvedValue(undefined),
  blocked2fa: false,
  threads: [] as SpaceThread[],
  leaveSpace: vi.fn(),
  spaceRequest: vi.fn().mockResolvedValue({ threads: [] }),
  createConversation: vi.fn(),
  createCategory: vi.fn(),
  invite: vi.fn(),
  inviteByUsername: vi.fn(),
  deleteOrClearConversation: vi.fn(),
  hideConversation: vi.fn(),
  shareWithSpace: vi.fn(),
}));

vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: { id: "u-1", username: "alice" } }),
  useUserStore: (pick: (state: { me: { second_factor: boolean } }) => unknown) =>
    pick({ me: { second_factor: false } }),
}));

vi.mock("@/features/agents", () => ({
  AgentAvatar: () => <span data-testid="agent-avatar" />,
  spaceAgentsAPI: { list: vi.fn().mockResolvedValue({ agents: [] }) },
}));

vi.mock("@/features/voice", () => ({
  CallDock: () => null,
  joinVoiceChannel: vi.fn(),
  useActiveVoiceChannel: () => null,
  useCallSpeaking: () => [],
  VoiceLobbySheet: () => null,
}));

vi.mock("@/features/spaces", () => ({
  ChatAvatar: () => <span data-testid="chat-avatar" />,
  SidebarTextThreads: ({
    threads,
    conversationId,
    onOpenThread,
  }: {
    threads: SpaceThread[];
    conversationId: string;
    onOpenThread: (rootId: string) => void;
  }) => {
    const mine = threads.filter((t) => (t.root.conversation_id ?? "") === conversationId);
    if (!mine.length) return null;
    return (
      <div data-testid={`text-threads-${conversationId}`}>
        {mine.map((t) => (
          <button key={t.root.id} type="button" onClick={() => onOpenThread(t.root.id)}>
            Thread {t.root.id}
          </button>
        ))}
      </div>
    );
  },
  channelAudience: (c: SpaceConversation) => c.audience ?? "space",
  channelLayout: (conversations: SpaceConversation[], categories: typeof mocks.categories) => ({
    loose: conversations.filter((c) => !c.category_id),
    categories: categories.map((category) => ({
      category,
      channels: conversations.filter((c) => c.category_id === category.id),
    })),
  }),
  conversationName: (c: SpaceConversation) => c.title || "Direct",
  directPeer: () => undefined,
  inviteToken: () => null,
  loadSpaceMembers: vi.fn().mockResolvedValue(undefined),
  refreshSpaceResource: vi.fn().mockResolvedValue(undefined),
  spaceCan: (space: Space | undefined, permission: string) => {
    if (!space) return false;
    if (space.role === "owner") return true;
    return (
      space.permissions ?? ["space.leave", "channels.create_single", "direct.start"]
    ).includes(permission as never);
  },
  spaceNavigationName: (space: Space) => space.name,
  spaceRequest: mocks.spaceRequest,
  spacesAPI: {
    createConversation: mocks.createConversation,
    createCategory: mocks.createCategory,
    invite: mocks.invite,
    inviteByUsername: mocks.inviteByUsername,
    deleteOrClearConversation: mocks.deleteOrClearConversation,
    hideConversation: mocks.hideConversation,
    shareWithSpace: mocks.shareWithSpace,
    pendingInvitations: vi.fn().mockResolvedValue({ invitations: [] }),
    roles: vi.fn().mockResolvedValue([]),
  },
  useBlockedBySecondFactor: () => mocks.blocked2fa,
  useBlockedIds: () => new Set<string>(),
  useMemberPicture: () => null,
  useSpaceConversations: () => ({
    conversations: mocks.conversations,
    categories: mocks.categories,
    error: mocks.error,
    retry: mocks.retry,
    upsert: mocks.upsert,
    remove: mocks.remove,
    upsertCategory: mocks.upsertCategory,
    removeCategory: mocks.removeCategory,
    reload: mocks.reload,
  }),
  useSpaceEveryoneUnread: () => 0,
  useSpaceResource: () => ({ data: [], error: null }),
  useSpaceThreads: () => mocks.threads,
  useSpacesStore: Object.assign(
    (
      pick: (state: {
        spaces: Space[];
        snapshotReady: boolean;
        error: null;
        referenceOnly: boolean;
        membersBySpace: Record<string, never[]>;
        leaveSpace: typeof mocks.leaveSpace;
        load: () => Promise<void>;
      }) => unknown,
    ) =>
      pick({
        spaces: mocks.spaces,
        snapshotReady: true,
        error: null,
        referenceOnly: mocks.referenceOnly,
        membersBySpace: {},
        leaveSpace: mocks.leaveSpace,
        load: vi.fn().mockResolvedValue(undefined),
      }),
    {
      getState: () => ({
        spaces: mocks.spaces,
        snapshotReady: true,
        error: null,
        referenceOnly: mocks.referenceOnly,
        membersBySpace: {},
        leaveSpace: mocks.leaveSpace,
        load: vi.fn().mockResolvedValue(undefined),
      }),
    },
  ),
  useVoicePresence: () => undefined,
  watchVoicePresence: () => () => undefined,
}));

vi.mock("@/shared/lib/account_presence", () => ({
  useAccountPresence: () => "offline",
}));

vi.mock("@/shared/lib/message_notices", () => ({
  chatMuteId: (_spaceId: string, channelId: string) => channelId,
  noticesMuted: () => false,
  setMutedWithNotice: vi.fn(),
  useMessageNotices: (pick: (state: { value: { muted: string[] } }) => unknown) =>
    pick({ value: { muted: [] } }),
  useMuted: () => ({ muted: false, bySpace: false, toggle: vi.fn() }),
}));

vi.mock("@/mobile/shell/mobile_navigation", () => ({
  openMobilePlace: nav.openMobilePlace,
  useMobileNavigation: Object.assign((pick: (state: typeof nav) => unknown) => pick(nav), {
    getState: () => nav,
  }),
}));

vi.mock("@/mobile/shell/space_agents", () => ({
  useSpaceAgent: () => ({ loaded: true, agent: undefined }),
}));

const { SpaceScreen } = await import("./SpaceScreen");

function renderSpace(spaceId = "sp-1") {
  return render(
    <TooltipProvider>
      <SpaceScreen spaceId={spaceId} />
    </TooltipProvider>,
  );
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  mocks.spaces = [];
  mocks.referenceOnly = false;
  mocks.conversations = [];
  mocks.categories = [];
  mocks.error = null;
  mocks.blocked2fa = false;
  mocks.threads = [];
});

describe("SpaceScreen", () => {
  it("renders MissingSpace when the space is not found", () => {
    renderSpace("missing");
    expect(screen.getByText("Space isn’t available")).toBeTruthy();
  });

  it("renders 2FA lock gate and navigates to Security settings on Turn on", () => {
    mocks.spaces = [{ id: "sp-1", name: "Vault", role: "member" } as Space];
    mocks.error = "Forbidden";
    mocks.blocked2fa = true;

    renderSpace("sp-1");
    expect(screen.getByText("Vault asks for two-factor authentication")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Turn on" }));
    expect(nav.setTab).toHaveBeenCalledWith("you");
  });

  it("shows loading state while channels and categories are empty", () => {
    mocks.spaces = [{ id: "sp-1", name: "Acme", role: "owner" } as Space];
    renderSpace("sp-1");
    expect(screen.queryByText("Channels couldn’t load")).toBeNull();
    expect(screen.queryByRole("navigation", { name: "Acme channels" })).toBeNull();
  });

  it("shows error state when channels fail to load and retries", () => {
    mocks.spaces = [{ id: "sp-1", name: "Acme", role: "owner" } as Space];
    mocks.error = "Server unreachable";
    renderSpace("sp-1");
    expect(screen.getByText("Channels couldn’t load")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(mocks.retry).toHaveBeenCalled();
  });

  it("renders categories, channels, and nested text threads", () => {
    mocks.spaces = [{ id: "sp-1", name: "Acme", role: "owner" } as Space];
    mocks.categories = [{ id: "cat-1", name: "General", default: true }];
    mocks.conversations = [
      {
        id: "ch-1",
        space_id: "sp-1",
        title: "design",
        kind: "text",
        audience: "space",
        category_id: "cat-1",
        unread_count: 2,
      } as SpaceConversation,
    ];
    mocks.threads = [
      {
        root: { id: "t-1", conversation_id: "ch-1", content: [] },
        unread_count: 1,
        last_reply_at: "2026-01-01T00:00:00Z",
      } as unknown as SpaceThread,
    ];

    renderSpace("sp-1");
    expect(screen.getByText("design")).toBeTruthy();
    expect(screen.getByTestId("text-threads-ch-1")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Thread t-1" }));
    expect(nav.openMobilePlace).toHaveBeenCalledWith(
      {
        kind: "channel",
        spaceId: "sp-1",
        conversationId: "ch-1",
        threadId: "t-1",
      },
      true,
    );
  });

  it("opens main as an agent channel only in a shared Space", () => {
    mocks.spaces = [{ id: "sp-1", name: "Acme", role: "owner" } as Space];
    mocks.categories = [{ id: "cat-1", name: "Channels", default: true }];
    mocks.conversations = [
      {
        id: "ch-main",
        title: "main",
        kind: "agent",
        agent_id: "agent-main",
        category_id: "cat-1",
        is_orchestrator: true,
        audience: "space",
      } as SpaceConversation,
    ];
    renderSpace("sp-1");
    expect(screen.queryByText("AI chat")).toBeNull();
    fireEvent.click(screen.getByText("main"));
    expect(nav.openMobilePlace).toHaveBeenCalledWith(
      { kind: "channel", spaceId: "sp-1", conversationId: "ch-main" },
      true,
    );
    cleanup();
    mocks.spaces = [{ ...mocks.spaces[0]!, is_personal: true }];
    renderSpace("sp-1");
    expect(screen.queryByText("Channels")).toBeNull();
    expect(screen.queryByText("main")).toBeNull();
  });

  it("opens channel row actions menu for editable channels", () => {
    mocks.spaces = [{ id: "sp-1", name: "Acme", role: "owner" } as Space];
    mocks.categories = [{ id: "cat-1", name: "General", default: true }];
    mocks.conversations = [
      {
        id: "ch-1",
        space_id: "sp-1",
        title: "design",
        kind: "text",
        audience: "space",
        category_id: "cat-1",
      } as SpaceConversation,
    ];

    renderSpace("sp-1");
    expect(screen.getByRole("button", { name: "design actions" })).toBeTruthy();
  });
});
