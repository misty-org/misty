import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty-ui/desktop";
import type { BotConversation } from "@misty/agent-kit/bots/botConversations";
import { useBotsStore } from "@features/agents/sessions";
import { makeBot } from "./bots.testSupport";

const mocks = vi.hoisted(() => ({
  open: vi.fn(),
  split: vi.fn(),
  route: undefined as string | undefined,
}));
vi.mock("@app/shell/spaceNavigation", () => ({
  openWorkPage: mocks.open,
  openWorkspaceRouteIn: mocks.split,
}));
vi.mock("@app/windows", async (original) => ({
  ...(await original<object>()),
  activeLayoutView: () => ({ route: mocks.route }),
}));
vi.mock("./botCards", () => ({ removeBot: vi.fn(), saveBotChange: vi.fn() }));

const { useBotsSidebarSection } = await import("./BotsSidebar");
const { WorkSidebarList } = await import("@features/agents/work/WorkSidebarList");
const { useBotChats } = await import("./botChats");

const chat = (id: string, bot_id: string, more: Partial<BotConversation> = {}) =>
  ({
    id,
    bot_id,
    title: id,
    last_text: "",
    last_from: "bot",
    last_at: "2026-12-26T10:00:00Z",
    unread: false,
    state: "idle",
    created_at: "2026-12-26T09:00:00Z",
    archived_at: null,
    ...more,
  }) as BotConversation;

function BotsSidebar() {
  const { section, dialogs } = useBotsSidebarSection({ account: "me", onOpen: vi.fn() });
  return (
    <>
      {dialogs}
      <WorkSidebarList bots={section} />
    </>
  );
}

const show = (route?: string) => {
  mocks.route = route;
  return render(
    <TooltipProvider>
      <BotsSidebar />
    </TooltipProvider>,
  );
};

beforeEach(() => {
  vi.clearAllMocks();
  useBotsStore.setState({
    account: "me",
    hydrated: true,
    botsById: {
      b1: makeBot(),
      b2: makeBot({ botId: "b2", name: "Hawk", sessionId: "hawk_first" }),
    },
  });
  useBotChats.setState({
    loaded: true,
    waiting: [],
    chats: [
      chat("chat_first", "b1"),
      chat("scout_group", "b1", { group_id: "g1" }),
      chat("hawk_first", "b2", { last_at: "2026-12-25T10:00:00Z", state: "working" }),
    ],
  });
});
afterEach(cleanup);

it("has one row for each Bot, which opens its one chat", () => {
  show("/bots?bot=b2");
  expect(screen.getByRole("button", { name: "Hawk" }).getAttribute("aria-current")).toBe("page");
  expect(screen.queryByText("scout_group")).toBeNull();
  expect(screen.queryByRole("button", { name: /New conversation/ })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Scout" }));
  expect(mocks.open).toHaveBeenCalledWith("/bots?bot=b1", expect.anything());
});
