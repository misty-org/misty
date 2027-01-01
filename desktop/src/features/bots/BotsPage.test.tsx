import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter, useLocation } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty-ui/desktop";
import type { BotConversation } from "@misty/agent-kit/bots/botConversations";
import { useActionQuestions } from "@features/agents";
import { useBotsStore } from "@features/agents/sessions";
import { makeBot, makeComputer, makeComputers } from "./bots.testSupport";

const mocks = vi.hoisted(() => ({
  computers: undefined as unknown,
  create: vi.fn(),
  shown: true,
}));
vi.mock("@app/windows", async (original) => ({
  ...(await original<object>()),
  useWorkspaceViewShown: () => mocks.shown,
}));
vi.mock("@features/account", async (original) => ({
  ...(await original<object>()),
  useAuth: () => ({ user: { id: "me" } }),
}));
vi.mock("@features/spaces/permissions", () => ({ AgentRulesButton: () => null }));
vi.mock("./useComputers", async (original) => ({
  ...(await original<object>()),
  useComputers: () => mocks.computers,
}));
vi.mock("./BotChat", () => ({
  BotChat: ({ bot, chatId }: { bot: { name: string }; chatId: string }) => (
    <p>{`Texting ${bot.name} in ${chatId}`}</p>
  ),
}));
vi.mock("./BotScreenPanel", () => ({ BotScreenPanel: () => <p>Its screen</p> }));
vi.mock("./BotSettings", () => ({ BotSettings: () => <p>Its settings</p> }));
vi.mock("./botCards", () => ({
  createBot: mocks.create,
  changeBot: vi.fn(),
  removeBot: vi.fn(),
  saveBotChange: vi.fn(),
}));

const { BotsPage } = await import("./BotsPage");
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
    ...more,
  }) as BotConversation;

function Page() {
  const { pathname, search } = useLocation();
  return (
    <>
      <output>{pathname + search}</output>
      <BotsPage route={pathname + search} tabId="tab" />
    </>
  );
}
const show = (route = "/bots") =>
  render(
    <TooltipProvider>
      <MemoryRouter initialEntries={[route]}>
        <Page />
      </MemoryRouter>
    </TooltipProvider>,
  );
const address = () => document.querySelector("output")!.textContent;

beforeEach(() => {
  vi.clearAllMocks();
  mocks.shown = true;
  mocks.computers = makeComputers();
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
      chat("scout_group", "b1", { last_at: "2026-12-20T10:00:00Z", group_id: "g1" }),
      chat("chat_first", "b1", { last_text: "All green", unread: true }),
      chat("hawk_first", "b2", { last_at: "2026-12-25T10:00:00Z", state: "working" }),
    ],
  });
});
afterEach(cleanup);

describe("the Bots page", () => {
  it("opens the Bot that was heard from last, and stays on it", async () => {
    show();
    expect(await screen.findByText("Texting Scout in chat_first")).toBeTruthy();
    await waitFor(() => expect(address()).toBe("/bots?bot=b1"));
    act(() =>
      useBotChats.setState((state) => ({
        chats: state.chats.map((item) =>
          item.id === "hawk_first" ? { ...item, last_at: "2026-12-26T11:00:00Z" } : item,
        ),
      })),
    );
    expect(screen.getByText("Texting Scout in chat_first")).toBeTruthy();
  });

  it("has one chat for a Bot, and opens another only for what it does in a group", async () => {
    const { unmount } = show("/bots?bot=b1&chat=an_old_one");
    expect(await screen.findByText("Texting Scout in chat_first")).toBeTruthy();
    unmount();
    show("/bots?bot=b1&chat=scout_group");
    expect(await screen.findByText("Texting Scout in scout_group")).toBeTruthy();
  });

  it("leaves its questions to the panel over the window while it is behind another page", async () => {
    mocks.shown = false;
    const { unmount } = show();
    await screen.findByText("Texting Scout in chat_first");
    expect(useActionQuestions.getState().openBotChat).toBe("");
    expect(address()).toBe("/bots");
    unmount();
    mocks.shown = true;
    show();
    await waitFor(() => expect(useActionQuestions.getState().openBotChat).toBe("chat_first"));
  });

  it("shows settings or the screen beside the chat, one at a time", async () => {
    show("/bots?bot=b1");
    fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
    expect(await screen.findByText("Its settings")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Screen" }));
    expect(await screen.findByText("Its screen")).toBeTruthy();
    expect(screen.queryByText("Its settings")).toBeNull();
  });

  it("says so when a link points at a Bot that is gone", async () => {
    show("/bots?bot=gone");
    expect(await screen.findByText("This Bot was deleted")).toBeTruthy();
  });
});

describe("making a Bot", () => {
  const say = (words: string) => {
    const box = screen.getByRole("textbox");
    fireEvent.change(box, { target: { value: words } });
    fireEvent.keyDown(box, { key: "Enter" });
  };

  it("asks three questions and nothing about folders, websites or powers", async () => {
    mocks.create.mockResolvedValue(makeBot());
    show("/bots?new=1");
    expect(await screen.findByText("What should this Bot do for you?")).toBeTruthy();
    say("Fix failing tests");
    fireEvent.click(await screen.findByText("Patch"));
    fireEvent.click(await screen.findByText("Short and plain"));
    await waitFor(() => expect(mocks.create).toHaveBeenCalledTimes(1));
    const { name, card } = mocks.create.mock.calls[0]![0];
    expect(name).toBe("Patch");
    expect(card).toMatchObject({
      job: "Fix failing tests",
      provider: "claude",
      default_device_id: "mini",
      permission_mode: "bypass",
      command_line_enabled: false,
      allowed_projects: [],
    });
    await waitFor(() => expect(address()).toContain("bot=b1"));
  });

  it("asks for the computer only when there is a choice", async () => {
    mocks.create.mockResolvedValue(makeBot());
    mocks.computers = makeComputers([
      makeComputer("mini"),
      makeComputer("tower", { name: "Tower", main: true }),
    ]);
    show("/bots?new=1");
    await screen.findByText("What should this Bot do for you?");
    say("Watch prices");
    say("Otto");
    fireEvent.click(await screen.findByText("Friendly"));
    expect(mocks.create).not.toHaveBeenCalled();
    fireEvent.click(await screen.findByText("Tower"));
    await waitFor(() =>
      expect(mocks.create.mock.calls[0]![0].card.default_device_id).toBe("tower"),
    );
  });

  it("sends someone without a signed-in agent to Hub", async () => {
    const bare = makeComputer("mini");
    bare.capabilities.providers = {};
    mocks.computers = makeComputers([bare]);
    show("/bots?new=1");
    const empty = await screen.findByText("A Bot needs a computer with a signed-in agent");
    expect(empty).toBeTruthy();
    fireEvent.click(within(document.body).getByRole("button", { name: "Open Hub" }));
    expect(address()).toBe("/hub?part=agents");
  });
});
