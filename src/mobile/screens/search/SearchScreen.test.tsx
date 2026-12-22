import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FormFactorProvider, Button, StackNavigator, TooltipProvider, useStack } from "@misty/ui";
import type { Space, SpaceConversation, SpaceSearchHit } from "@/features/spaces";
import type { BotRecord } from "@/features/sessions/bots_store";
import type { AgentProfile } from "@/shared/schemas";

const mocks = vi.hoisted(() => ({
  spaces: [] as Space[],
  botsById: {} as Record<string, BotRecord>,
  hydrateBots: vi.fn<(account: string) => Promise<void>>(),
  conversationsBySpace: {} as Record<string, SpaceConversation[]>,
  agentsBySpace: {} as Record<string, { agents: AgentProfile[] } | { error: string }>,
  loadAgents: vi.fn<(spaceId: string) => Promise<void>>(),
  conversations: vi.fn<(spaceId: string) => Promise<{ conversations: SpaceConversation[] }>>(),
  searchSpaceText:
    vi.fn<
      (
        spaceId: string,
        query: string,
        signal?: AbortSignal,
        options?: { tasks?: boolean; limit?: number },
      ) => Promise<SpaceSearchHit[]>
    >(),
  nav: {
    searchOpen: true,
    dismissSearch: vi.fn(),
    tab: "search" as "spaces" | "search" | "tasks" | "you",
    activeSpaceId: "space-1",
    setTab: vi.fn(),
    open: vi.fn(),
  },
}));

vi.mock("../computers/ComputersScreen", () => ({
  devicesRoute: { key: "computers", render: () => <div>Remote devices</div> },
}));
vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: { id: "user-1", username: "alex", email: "alex@example.com" } }),
  AccountSection: () => <div>AccountSectionView</div>,
  TwoFactorSection: () => <div>TwoFactorSectionView</div>,
  PasswordSection: () => <div>PasswordSectionView</div>,
  SessionsSection: () => <div>SessionsSectionView</div>,
  ServerSection: () => <div>ServerSectionView</div>,
}));

vi.mock("@/features/presence", () => ({
  BlockedSection: () => <div>BlockedSectionView</div>,
}));

vi.mock("@/features/settings", () => ({
  NotificationsSection: () => <div>NotificationsSectionView</div>,
}));

vi.mock("@/features/agents", () => ({
  shortAgo: () => "1d",
  AgentAvatar: ({ agent }: { agent?: AgentProfile }) => (
    <span data-testid={`agent-avatar-${agent?.id ?? "unknown"}`} />
  ),
}));

vi.mock("@/features/sessions/bots_store", () => ({
  useBotsStore: Object.assign(
    (
      selector: (state: {
        botsById: typeof mocks.botsById;
        hydrated: boolean;
        account: string;
      }) => unknown,
    ) => selector({ botsById: mocks.botsById, hydrated: true, account: "user-1" }),
    {
      getState: () => ({
        botsById: mocks.botsById,
        hydrated: true,
        account: "user-1",
        hydrate: mocks.hydrateBots,
      }),
    },
  ),
}));

vi.mock("@/features/spaces", () => ({
  SpaceAvatar: ({ space }: { space: Space }) => <span data-testid={`space-avatar-${space.id}`} />,
  spaceNavigationName: (space: Space) => space.name,
  conversationName: (conversation: SpaceConversation) => conversation.title,
  spacesAPI: {
    conversations: (spaceId: string) => mocks.conversations(spaceId),
  },
  searchSpaceText: (
    spaceId: string,
    query: string,
    signal?: AbortSignal,
    options?: { tasks?: boolean; limit?: number },
  ) => mocks.searchSpaceText(spaceId, query, signal, options),
  useSpacesStore: Object.assign(
    (selector: (state: { spaces: Space[] }) => unknown) => selector({ spaces: mocks.spaces }),
    { getState: () => ({ spaces: mocks.spaces }) },
  ),
}));

vi.mock("@/shared/platform/MobileSurface", () => ({
  MobilePageWrapper: ({ title, children }: { title: string; children: React.ReactNode }) => {
    const stack = useStack();
    return (
      <div>
        {stack?.canGoBack ? (
          <Button variant="quiet" onClick={() => stack.pop()}>
            Back
          </Button>
        ) : null}
        <h1>{title}</h1>
        {children}
      </div>
    );
  },
}));

vi.mock("@/mobile/shell/mobile_navigation", () => ({
  openMobilePlace: (place: unknown, push = false) => mocks.nav.open(place, push),
  useMobileNavigation: Object.assign(
    (selector: (state: typeof mocks.nav) => unknown) => selector(mocks.nav),
    { getState: () => mocks.nav },
  ),
}));

vi.mock("@/mobile/shell/space_agents", () => ({
  useMobileSpaceAgents: Object.assign(
    (selector: (state: { bySpace: typeof mocks.agentsBySpace }) => unknown) =>
      selector({ bySpace: mocks.agentsBySpace }),
    {
      getState: () => ({
        bySpace: mocks.agentsBySpace,
        load: mocks.loadAgents,
      }),
    },
  ),
}));

const { SearchScreen } = await import("./SearchScreen");

const spaceA = { id: "space-1", name: "Harbor", updated_at: "2026-01-01T00:00:00Z" } as Space;
const spaceB = { id: "space-2", name: "Studio", updated_at: "2026-01-01T00:00:00Z" } as Space;

const conversationsA: SpaceConversation[] = [
  {
    id: "conv-general",
    space_id: "space-1",
    kind: "text",
    title: "design-crit",
    archived_at: null,
    is_orchestrator: false,
  } as unknown as SpaceConversation,
  {
    id: "conv-agent-atlas",
    space_id: "space-1",
    kind: "agent",
    agent_id: "agent-atlas",
    title: "Atlas",
    archived_at: null,
    is_orchestrator: false,
  } as unknown as SpaceConversation,
];

const conversationsB: SpaceConversation[] = [
  {
    id: "conv-studio-chat",
    space_id: "space-2",
    kind: "text",
    title: "soundcheck",
    archived_at: null,
    is_orchestrator: false,
  } as unknown as SpaceConversation,
  {
    id: "conv-agent-nova",
    space_id: "space-2",
    kind: "agent",
    agent_id: "agent-nova",
    title: "Nova",
    archived_at: null,
    is_orchestrator: false,
  } as unknown as SpaceConversation,
];

const agentAtlas = {
  id: "agent-atlas",
  name: "Atlas",
  description: "Design helper",
} as AgentProfile;

const agentNova = {
  id: "agent-nova",
  name: "Nova",
  description: "Audio helper",
} as AgentProfile;

function renderSearch() {
  return render(
    <FormFactorProvider value="touch">
      <TooltipProvider shortcutHints={false}>
        <StackNavigator
          label="Search"
          initialRoutes={[{ key: "search", render: () => <SearchScreen /> }]}
        />
      </TooltipProvider>
    </FormFactorProvider>,
  );
}

beforeEach(() => {
  Element.prototype.scrollIntoView ??= () => undefined;
  vi.useFakeTimers();
  mocks.spaces = [spaceA, spaceB];
  mocks.botsById = {};
  mocks.hydrateBots.mockReset().mockResolvedValue(undefined);
  mocks.conversationsBySpace = {
    "space-1": conversationsA,
    "space-2": conversationsB,
  };
  mocks.agentsBySpace = {
    "space-1": { agents: [agentAtlas] },
    "space-2": { agents: [agentNova] },
  };
  mocks.nav.activeSpaceId = "space-1";
  mocks.nav.setTab.mockReset();
  mocks.nav.open.mockReset();
  mocks.loadAgents.mockReset().mockResolvedValue(undefined);
  mocks.conversations.mockReset().mockImplementation(async (spaceId) => ({
    conversations: mocks.conversationsBySpace[spaceId] ?? [],
  }));
  mocks.searchSpaceText.mockReset().mockResolvedValue([]);
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("SearchScreen", () => {
  it("shows destinations without fetching results until a query is entered", () => {
    renderSearch();
    expect(screen.getByRole("combobox", { name: "Search" })).toBeTruthy();
    expect(screen.getByText("Jump to")).toBeTruthy();
    expect(screen.queryByText("Harbor")).toBeNull();
    expect(screen.queryByText("Atlas")).toBeNull();
    expect(screen.queryByText("Profile")).toBeNull();
    expect(screen.queryByText(/Nothing matches/)).toBeNull();
    expect(mocks.searchSpaceText).not.toHaveBeenCalled();
  });

  it("opens the existing tabs from Jump to", () => {
    renderSearch();
    for (const [label, tab] of [
      ["Work", "work"],
      ["Tasks", "tasks"],
      ["Chats", "spaces"],
      ["You", "you"],
    ] as const) {
      fireEvent.click(screen.getByRole("button", { name: label }));
      expect(mocks.nav.setTab).toHaveBeenLastCalledWith(tab);
    }
  });

  it("excludes unreadable channels and skips desktop-only scopes", async () => {
    mocks.conversationsBySpace["space-1"] = [{ ...conversationsA[0]!, readable: false }];
    renderSearch();
    const input = screen.getByRole("combobox", { name: "Search" });
    fireEvent.change(input, { target: { value: "#design-crit" } });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(220);
    });
    expect(mocks.conversations).toHaveBeenCalledWith("space-1");
    expect(screen.queryByRole("option", { name: "design-crit" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Files" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Commands" })).toBeNull();
  });

  it("finds Spaces, channels, agents, tasks, messages, and settings and opens them on tap", async () => {
    mocks.searchSpaceText.mockImplementation(async (spaceId) => {
      if (spaceId !== "space-1") return [];
      return [
        {
          kind: "task",
          id: "task-1",
          title: "Harbor launch checklist",
          text: "Review Harbor launch items",
          href: "/spaces/space-1/tasks",
          updatedAt: "2026-01-02T00:00:00Z",
        },
        {
          kind: "message",
          id: "msg-1",
          title: "design-crit",
          text: "Harbor feedback is ready",
          href: "/spaces/space-1/chat?conversation=conv-general",
          updatedAt: "2026-01-02T00:00:00Z",
        },
      ];
    });

    renderSearch();
    const input = screen.getByRole("combobox", { name: "Search" });

    fireEvent.change(input, { target: { value: "Harbor" } });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(200);
    });

    fireEvent.click(screen.getByRole("option", { name: "Harbor" }));
    expect(mocks.nav.open).toHaveBeenCalledWith({ kind: "space", spaceId: "space-1" }, false);

    fireEvent.click(screen.getByRole("option", { name: "Harbor launch checklist" }));
    expect(mocks.nav.open).toHaveBeenCalledWith(
      { kind: "section", spaceId: "space-1", section: "tasks", taskSearch: "?task=task-1" },
      false,
    );

    fireEvent.click(screen.getByRole("option", { name: "design-crit" }));
    expect(mocks.nav.open).toHaveBeenCalledWith(
      {
        kind: "channel",
        spaceId: "space-1",
        conversationId: "conv-general",
        messageId: "msg-1",
      },
      false,
    );

    fireEvent.change(input, { target: { value: "Atlas" } });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(200);
    });
    fireEvent.click(screen.getByRole("option", { name: "Atlas" }));
    expect(mocks.nav.open).toHaveBeenCalledWith(
      { kind: "channel", spaceId: "space-1", conversationId: "conv-agent-atlas" },
      false,
    );

    fireEvent.change(input, { target: { value: "theme" } });
    fireEvent.click(screen.getByRole("option", { name: "Theme" }));
    expect(mocks.nav.setTab).toHaveBeenCalledWith("you");

    fireEvent.change(input, { target: { value: "computers" } });
    fireEvent.click(screen.getByRole("option", { name: "Devices" }));
    expect(screen.getByText("Remote devices")).toBeTruthy();
  });

  it("narrows results with @, /, #, and ! prefixes", async () => {
    mocks.searchSpaceText.mockImplementation(async (spaceId) => [
      {
        kind: "message",
        id: `msg-${spaceId}`,
        title: spaceId === "space-1" ? "design-crit" : "soundcheck",
        text: "release notes are posted",
        href: `/spaces/${spaceId}/chat?conversation=${spaceId === "space-1" ? "conv-general" : "conv-studio-chat"}`,
        updatedAt: "2026-01-02T00:00:00Z",
      },
    ]);

    renderSearch();
    const input = screen.getByRole("combobox", { name: "Search" });

    fireEvent.change(input, { target: { value: "@" } });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(20);
    });
    expect(screen.getByRole("option", { name: "Atlas" })).toBeTruthy();
    expect(screen.getByRole("option", { name: "Nova" })).toBeTruthy();
    expect(screen.queryByRole("option", { name: "Harbor" })).toBeNull();
    expect(screen.queryByRole("option", { name: "Profile" })).toBeNull();

    fireEvent.change(input, { target: { value: "/security" } });
    expect(screen.getByRole("option", { name: "Security" })).toBeTruthy();
    expect(screen.queryByRole("option", { name: "Atlas" })).toBeNull();
    fireEvent.click(screen.getByRole("option", { name: "Security" }));
    expect(screen.getByText("TwoFactorSectionView")).toBeTruthy();
    expect(screen.getByText("PasswordSectionView")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Back" }));

    fireEvent.change(input, { target: { value: "#" } });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(20);
    });
    expect(screen.getByRole("option", { name: "design-crit" })).toBeTruthy();
    expect(screen.getByRole("option", { name: "Atlas" })).toBeTruthy();
    expect(screen.queryByRole("option", { name: "soundcheck" })).toBeNull();
    expect(screen.queryByRole("option", { name: "Nova" })).toBeNull();

    fireEvent.change(input, { target: { value: "!release" } });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(200);
    });
    expect(mocks.searchSpaceText).toHaveBeenCalledWith(
      "space-1",
      "release",
      expect.any(AbortSignal),
      { tasks: false, limit: 8 },
    );
    expect(screen.getByRole("option", { name: "design-crit" })).toBeTruthy();
    expect(screen.getByRole("option", { name: "soundcheck" })).toBeTruthy();
  });

  it("shows loading while remote search is in flight and no-results when nothing matches", async () => {
    let resolveSearch: ((hits: SpaceSearchHit[]) => void) | undefined;
    mocks.searchSpaceText.mockImplementation(
      () =>
        new Promise<SpaceSearchHit[]>((resolve) => {
          resolveSearch = resolve;
        }),
    );

    renderSearch();
    const input = screen.getByRole("combobox", { name: "Search" });

    fireEvent.change(input, { target: { value: "zzzz-missing" } });
    expect(screen.getByRole("status", { name: "Searching" })).toBeTruthy();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(200);
    });
    expect(screen.getByRole("status", { name: "Searching" })).toBeTruthy();

    await act(async () => {
      resolveSearch?.([]);
      await Promise.resolve();
    });

    mocks.searchSpaceText.mockResolvedValue([]);
    fireEvent.change(input, { target: { value: "qqqq-none" } });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(200);
    });
    expect(screen.getByText("Nothing matches “qqqq-none”")).toBeTruthy();
  });

  it("shows an error state with retry when remote search fails", async () => {
    mocks.searchSpaceText.mockRejectedValueOnce(new Error("Network offline"));
    mocks.searchSpaceText.mockRejectedValueOnce(new Error("Network offline"));

    renderSearch();
    const input = screen.getByRole("combobox", { name: "Search" });

    fireEvent.change(input, { target: { value: "!budget" } });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(200);
    });

    expect(screen.getByRole("alert")).toBeTruthy();
    expect(screen.getByText("Search couldn’t finish")).toBeTruthy();
    expect(screen.getByText("Network offline")).toBeTruthy();
    expect(screen.queryByText(/Nothing matches/)).toBeNull();

    mocks.searchSpaceText.mockImplementation(async (spaceId) =>
      spaceId === "space-1"
        ? [
            {
              kind: "message",
              id: "msg-budget",
              title: "design-crit",
              text: "Budget approved",
              href: "/spaces/space-1/chat?conversation=conv-general",
            },
          ]
        : [],
    );

    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(200);
    });

    expect(screen.queryByText("Search couldn’t finish")).toBeNull();
    expect(screen.getByRole("option", { name: "design-crit" })).toBeTruthy();
  });

  it("includes owner Bots in search hits and opens the remote Bot thread without local CLI", async () => {
    mocks.botsById = {
      "bot-deploy": {
        botId: "bot-deploy",
        account: "user-1",
        name: "Deploy Bot",
        avatar: null,
        deviceId: "host-1",
        deviceName: "Studio Mac",
        locationOverride: null,
        provider: "codex",
        model: "",
        instructions: "",
        sessionId: "sess-deploy",
        archived: false,
        createdAt: 1000,
        updatedAt: 2000,
      },
    };

    renderSearch();
    const input = screen.getByRole("combobox", { name: "Search" });
    fireEvent.change(input, { target: { value: "Deploy" } });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(200);
    });

    fireEvent.click(screen.getByRole("option", { name: "Deploy Bot" }));
    expect(mocks.nav.open).toHaveBeenCalledWith({ kind: "bot", botId: "bot-deploy" }, false);
  });
});
