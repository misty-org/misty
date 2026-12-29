import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useBotsStore } from "@/features/sessions";
import { openRouteEvent } from "@/shared/lib/open_route";
import { makeBot, makeComputers, makeQuestion } from "./bots.test_support";

const mocks = vi.hoisted(() => ({
  answer: vi.fn(),
  change: vi.fn(),
  open: vi.fn(),
  refresh: vi.fn(async () => []),
}));
vi.mock("@/features/account", async (original) => ({
  ...(await original<object>()),
  useAuth: () => ({ user: { id: "me" } }),
}));
vi.mock("@/features/account/remote_devices", async (original) => ({
  ...(await original<object>()),
  answerQuestion: mocks.answer,
}));
vi.mock("./bot_cards", () => ({ changeBot: mocks.change, ensureLeadBot: vi.fn() }));
vi.mock("./bot_chats", async (original) => ({
  ...(await original<object>()),
  refreshWaiting: mocks.refresh,
}));
vi.mock("./use_computers", async (original) => ({
  ...(await original<object>()),
  useComputers: () => makeComputers(),
}));
vi.mock("@/native/agent_control", () => ({
  openBotSiteSignIn: mocks.open,
  finishBotSiteSignIn: vi.fn(),
}));

const { useActionQuestions } = await import("@/features/agents");
const { default: FloatingBotQuestion } = await import("./FloatingBotQuestion");

const routes: string[] = [];
const heard = (event: Event) => routes.push((event as CustomEvent<{ route: string }>).detail.route);

beforeEach(() => {
  vi.clearAllMocks();
  routes.length = 0;
  mocks.answer.mockResolvedValue(undefined);
  mocks.open.mockResolvedValue({ tabId: "t1" });
  useBotsStore.setState({ botsById: { b1: makeBot() } });
  window.addEventListener(openRouteEvent, heard);
});
afterEach(() => {
  window.removeEventListener(openRouteEvent, heard);
  cleanup();
});

it("saves an always answer on the Bot's card and closes the question", async () => {
  const question = makeQuestion({ session_id: "chat_2" });
  useActionQuestions.setState({ items: [{ id: question.id, question } as never] });
  render(<FloatingBotQuestion question={question} />);
  fireEvent.click(screen.getByRole("button", { name: "Always allow" }));
  await waitFor(() => expect(useActionQuestions.getState().items).toEqual([]));
  expect(mocks.change).toHaveBeenCalledTimes(1);
  expect(mocks.answer.mock.calls[0]![2]).toBe("allowed_always");
});

it("really signs in: the page opens beside the Bot's chat, and nothing is answered yet", async () => {
  const question = makeQuestion({
    kind: "sign_in",
    action: "browser.sign_in",
    session_id: "chat_2",
    details: { site: "mail.example", origin: "https://mail.example" },
  });
  render(<FloatingBotQuestion question={question} />);
  expect(screen.queryByRole("button", { name: /Allow/ })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
  await waitFor(() => expect(routes).toHaveLength(1));
  expect(routes[0]).toMatch(/bot=b1&chat=chat_2$/);
  expect(mocks.open.mock.calls[0]![0].origin).toBe("https://mail.example");
  expect(mocks.answer).not.toHaveBeenCalled();
});

it("only shows the way to the chat of a Bot it doesn't know yet", () => {
  useBotsStore.setState({ botsById: {} });
  render(<FloatingBotQuestion question={makeQuestion({ session_id: "chat_2" })} />);
  expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual([
    "Open its chat",
  ]);
});
