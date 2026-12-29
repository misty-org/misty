import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import type { BotConversation } from "@misty/work/bots/bot_conversations";
import { useBotsStore } from "@/features/sessions";
import { makeBot } from "./bots.test_support";

const mocks = vi.hoisted(() => ({
  open: vi.fn(),
  split: vi.fn(),
  route: undefined as string | undefined,
  next: new Map<string, string>(),
}));
vi.mock("@/desktop/shell/DesktopLayout/space_navigation", () => ({
  openWorkPage: mocks.open,
  openWorkspaceRouteIn: mocks.split,
}));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  activeLayoutView: () => ({ route: mocks.route }),
}));
vi.mock("./bot_automations", async (original) => ({
  ...(await original<object>()),
  useNextRuns: () => mocks.next,
}));
vi.mock("./bot_cards", () => ({ removeBot: vi.fn(), saveBotChange: vi.fn() }));

const { nextRunText } = await import("./bot_automations");
const { BotsSidebar } = await import("./BotsSidebar");
const { useBotChats } = await import("./bot_chats");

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

const show = (route?: string) => {
  mocks.route = route;
  return render(
    <TooltipProvider>
      <BotsSidebar account="me" onOpen={vi.fn()} />
    </TooltipProvider>,
  );
};

beforeEach(() => {
  vi.clearAllMocks();
  mocks.next = new Map();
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

it("says when a Bot works next by itself", () => {
  const at = new Date(Date.now() + 86_400_000).toISOString();
  mocks.next = new Map([["b1", at]]);
  show();
  expect(screen.getByRole("button", { name: `Scout, next ${nextRunText(at)}` })).toBeTruthy();
});
