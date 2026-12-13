import { createContext } from "react";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { MemoryRouter } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Space, SpaceConversation, SpaceMember } from "@/features/spaces";

const mocks = vi.hoisted(() => ({
  spaces: [] as Space[],
  membersBySpace: {} as Record<string, SpaceMember[]>,
  conversations: [] as SpaceConversation[],
  loading: false,
  error: null as string | null,
  retry: vi.fn(),
  loadSpaceMembers: vi.fn().mockResolvedValue(undefined),
  hideChatMembers: vi.fn(),
  openMobilePlace: vi.fn(),
}));

const PersonOpenerContextMock = createContext<((member: SpaceMember) => void) | null>(null);

vi.mock("@/features/spaces", () => ({
  PersonOpenerContext: PersonOpenerContextMock,
  SpaceChat: (props: {
    spaceId: string;
    spaceName: string;
    conversationId: string;
  }) => (
    <div
      data-testid="space-chat"
      data-space-id={props.spaceId}
      data-space-name={props.spaceName}
      data-conversation-id={props.conversationId}
    />
  ),
  hideChatMembers: mocks.hideChatMembers,
  loadSpaceMembers: mocks.loadSpaceMembers,
  useChatBar: () => ({
    searchedText: "",
    closeSearch: vi.fn(),
    actions: undefined,
    search: undefined,
  }),
  useDirectChat: () => undefined,
  useSpaceConversations: () => ({
    conversations: mocks.conversations,
    loading: mocks.loading,
    error: mocks.error,
    retry: mocks.retry,
  }),
  useSpacesStore: (pick: (state: {
    spaces: Space[];
    snapshotReady: boolean;
    error: string | null;
    load: () => Promise<void>;
    membersBySpace: Record<string, SpaceMember[]>;
  }) => unknown) =>
    pick({
      spaces: mocks.spaces,
      snapshotReady: true,
      error: null,
      load: vi.fn().mockResolvedValue(undefined),
      membersBySpace: mocks.membersBySpace,
    }),
}));

vi.mock("@/shared/lib/message_notices", () => ({
  chatMuteId: (spaceId: string, channelId: string) => `${spaceId}:${channelId}`,
}));

vi.mock("@/mobile/shell/mobile_navigation", () => ({
  openMobilePlace: mocks.openMobilePlace,
}));

vi.mock("@/mobile/screens/agents/AgentChannelScreen", () => ({
  AgentChannelScreen: (props: { conversation: SpaceConversation; threadId?: string }) => (
    <div
      data-testid="agent-channel-screen"
      data-conversation-id={props.conversation.id}
      data-thread-id={props.threadId ?? ""}
    />
  ),
}));

const { ChannelScreen } = await import("./ChannelScreen");

function renderChannel(props: {
  spaceId: string;
  conversationId: string;
  messageId?: string;
  threadId?: string;
}) {
  return render(
    <MemoryRouter>
      <TooltipProvider>
        <ChannelScreen {...props} />
      </TooltipProvider>
    </MemoryRouter>,
  );
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  mocks.spaces = [];
  mocks.membersBySpace = {};
  mocks.conversations = [];
  mocks.loading = false;
  mocks.error = null;
});

describe("ChannelScreen", () => {
  it("renders MissingSpace when the space is not found", () => {
    renderChannel({ spaceId: "missing", conversationId: "ch-1" });
    expect(screen.getByText("Space isn’t available")).toBeTruthy();
  });

  it("renders loading state while the channel is still loading", () => {
    mocks.spaces = [{ id: "sp-1", name: "Acme", role: "owner" } as Space];
    mocks.loading = true;

    renderChannel({ spaceId: "sp-1", conversationId: "ch-1" });
    expect(screen.queryByText("Channel couldn’t load")).toBeNull();
    expect(screen.queryByText("Channel isn’t available")).toBeNull();
    expect(screen.queryByTestId("space-chat")).toBeNull();
  });

  it("renders error state and invokes retry on Try again", () => {
    mocks.spaces = [{ id: "sp-1", name: "Acme", role: "owner" } as Space];
    mocks.error = "Network unavailable";

    renderChannel({ spaceId: "sp-1", conversationId: "ch-1" });
    expect(screen.getByText("Channel couldn’t load")).toBeTruthy();
    expect(screen.getByText("Network unavailable")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(mocks.retry).toHaveBeenCalledTimes(1);
  });

  it("renders empty state when the channel is unavailable", () => {
    mocks.spaces = [{ id: "sp-1", name: "Acme", role: "owner" } as Space];

    renderChannel({ spaceId: "sp-1", conversationId: "ch-missing" });
    expect(screen.getByText("Channel isn’t available")).toBeTruthy();
  });

  it("renders SpaceChat for a text channel and loads missing space members", () => {
    mocks.spaces = [{ id: "sp-1", name: "Acme", role: "owner" } as Space];
    mocks.conversations = [
      {
        id: "ch-1",
        space_id: "sp-1",
        title: "general",
        kind: "text",
        audience: "space",
      } as SpaceConversation,
    ];

    renderChannel({ spaceId: "sp-1", conversationId: "ch-1", messageId: "m-1" });
    const chat = screen.getByTestId("space-chat");
    expect(chat.getAttribute("data-space-id")).toBe("sp-1");
    expect(chat.getAttribute("data-space-name")).toBe("Acme");
    expect(chat.getAttribute("data-conversation-id")).toBe("ch-1");
    expect(mocks.loadSpaceMembers).toHaveBeenCalledWith("sp-1");
  });

  it("routes agent channels to AgentChannelScreen with threadId", () => {
    mocks.spaces = [{ id: "sp-1", name: "Acme", role: "owner" } as Space];
    mocks.conversations = [
      {
        id: "ag-1",
        space_id: "sp-1",
        title: "builder",
        kind: "agent",
        audience: "space",
      } as SpaceConversation,
    ];

    renderChannel({ spaceId: "sp-1", conversationId: "ag-1", threadId: "th-42" });
    const screenEl = screen.getByTestId("agent-channel-screen");
    expect(screenEl.getAttribute("data-conversation-id")).toBe("ag-1");
    expect(screenEl.getAttribute("data-thread-id")).toBe("th-42");
  });
});
