import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { handOverSignIn, QuestionCard } from "./BotQuestions";
import { makeBot, makeQuestion } from "./bots.test_support";
import type { BotComputer } from "./use_computers";

const mocks = vi.hoisted(() => ({
  answer: vi.fn(),
  change: vi.fn(),
  open: vi.fn(),
  finish: vi.fn(),
}));
vi.mock("@/features/account", async (original) => ({
  ...(await original<object>()),
  useAuth: () => ({ user: { id: "me" } }),
}));
vi.mock("@/features/account/remote_devices", async (original) => ({
  ...(await original<object>()),
  answerQuestion: mocks.answer,
}));
vi.mock("./bot_cards", () => ({ changeBot: mocks.change }));
vi.mock("@/native/agent_control", () => ({
  openBotSiteSignIn: mocks.open,
  finishBotSiteSignIn: mocks.finish,
}));

const bot = makeBot();
const here = { id: "mini", name: "Mac mini", online: true, here: true } as BotComputer;
const signIn = makeQuestion({
  kind: "sign_in",
  action: "site.sign_in",
  summary: "Sign in to mail.example",
  details: { site: "mail.example", origin: "https://mail.example" },
});
const show = (question = makeQuestion(), computer = here) => {
  const calls = { onAnswered: vi.fn(), onSignInPage: vi.fn() };
  render(<QuestionCard question={question} bot={bot} computer={computer} {...calls} />);
  return calls;
};

beforeEach(() => {
  vi.clearAllMocks();
  mocks.answer.mockResolvedValue(undefined);
  mocks.change.mockResolvedValue(bot);
  mocks.open.mockResolvedValue({ tabId: "t1" });
  mocks.finish.mockResolvedValue(undefined);
});
afterEach(cleanup);

it("saves the new card before an always answer goes out", async () => {
  const project = "/work/shop";
  const { onAnswered } = show(
    makeQuestion({
      action: "project.open",
      summary: "Work in shop",
      details: { add: { projects: [project] } },
    }),
  );
  fireEvent.click(screen.getByRole("button", { name: "Always allow" }));
  await waitFor(() => expect(onAnswered).toHaveBeenCalledWith("q1"));
  expect(mocks.change.mock.calls[0]![1].card.allowed_projects).toEqual([project]);
  expect(mocks.answer.mock.calls[0]![2]).toBe("allowed_always");
  expect(mocks.change.mock.invocationCallOrder[0]!).toBeLessThan(
    mocks.answer.mock.invocationCallOrder[0]!,
  );
});

it("changes no card for this job only", async () => {
  const { onAnswered } = show(makeQuestion({ details: { add: { projects: ["/work/shop"] } } }));
  fireEvent.click(screen.getByRole("button", { name: "Allow for this job" }));
  await waitFor(() => expect(onAnswered).toHaveBeenCalled());
  expect(mocks.change).not.toHaveBeenCalled();
});

it("lets the owner sign in on the page and go on with Done", async () => {
  const { onAnswered, onSignInPage } = show(signIn);
  expect(screen.getByText(/never sees your password/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
  await waitFor(() => expect(onSignInPage).toHaveBeenCalledWith("t1"));
  expect(mocks.answer).not.toHaveBeenCalled();
  fireEvent.click(await screen.findByRole("button", { name: "Done" }));
  await waitFor(() => expect(onAnswered).toHaveBeenCalled());
  expect(mocks.finish).toHaveBeenCalledWith({
    accountId: "me",
    botId: "b1",
    tabId: "t1",
    done: true,
  });
  expect(onSignInPage).toHaveBeenLastCalledWith("");
});

it("offers a sign-in only on the Bot's own computer", () => {
  show(signIn, { ...here, here: false });
  expect(screen.queryByRole("button", { name: "Sign in" })).toBeNull();
  expect(screen.getByText(/Open Misty on Mac mini to sign in/)).toBeTruthy();
});

it("opens nothing for a sign-in that doesn't say which website", () => {
  show({ ...signIn, details: { host: "mail.example", url: "https://mail.example/login" } });
  expect(screen.queryByRole("button", { name: "Sign in" })).toBeNull();
  expect(screen.getByRole("button", { name: "Skip" })).toBeTruthy();
  expect(screen.getByText(/wasn’t told which website/)).toBeTruthy();
});

it("goes on with the page the owner opened from the panel over the window", async () => {
  handOverSignIn(signIn.id, "t9");
  const { onSignInPage, onAnswered } = show(signIn);
  expect(onSignInPage).toHaveBeenCalledWith("t9");
  expect(mocks.open).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  await waitFor(() => expect(onAnswered).toHaveBeenCalled());
  expect(mocks.finish.mock.calls[0]![0].tabId).toBe("t9");
  cleanup();
  // Another time it starts anew.
  show(signIn);
  expect(screen.getByRole("button", { name: "Sign in" })).toBeTruthy();
});
