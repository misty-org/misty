import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { BotSitesPanel } from "./BotSitesPanel";
import { makeBot, makeComputer, makeComputers } from "./bots.test_support";

const mocks = vi.hoisted(() => ({ list: vi.fn(), clear: vi.fn(), change: vi.fn() }));
vi.mock("@/native/agent_control", () => ({
  listBotSitesLocal: mocks.list,
  clearBotSiteSignIn: mocks.clear,
}));
vi.mock("@/shared/platform/os", async (original) => ({
  ...(await original<object>()),
  browserAvailable: () => true,
}));
vi.mock("./bot_cards", () => ({ changeBot: mocks.change }));

const site = (origin: string) => ({
  origin,
  label: origin.slice(8),
  mode: "my_sites" as const,
  click_allowed: false,
});
const bot = makeBot({ card: { sites: [site("https://a.example"), site("https://b.example")] } });

beforeEach(() => {
  vi.clearAllMocks();
  mocks.list.mockResolvedValue([{ origin: "https://A.example", status: "signed_in" }]);
  mocks.change.mockResolvedValue(bot);
});
afterEach(cleanup);

it("signs in on the Bot's own computer, and only where it isn't yet", async () => {
  const onSignIn = vi.fn();
  render(<BotSitesPanel bot={bot} computers={makeComputers()} onSignIn={onSignIn} />);
  expect(await screen.findByText("Signed in")).toBeTruthy();
  expect(mocks.list).toHaveBeenCalledWith({ accountId: "me", botId: "b1" });
  fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
  expect(onSignIn).toHaveBeenCalledWith("https://b.example");
});

it("never reads sign-ins from another computer", () => {
  const computers = makeComputers(
    [makeComputer("mini"), makeComputer("laptop", { name: "Laptop" })],
    "laptop",
  );
  render(<BotSitesPanel bot={bot} computers={computers} onSignIn={vi.fn()} />);
  expect(screen.queryByRole("button", { name: "Sign in" })).toBeNull();
  expect(screen.getByText(/Sign-ins are kept on Mac mini/)).toBeTruthy();
  expect(mocks.list).not.toHaveBeenCalled();
});

it("saves the switch as it is flipped", async () => {
  render(<BotSitesPanel bot={bot} computers={makeComputers()} onSignIn={vi.fn()} />);
  fireEvent.click(screen.getByRole("switch", { name: "Read public websites" }));
  await waitFor(() =>
    expect(mocks.change).toHaveBeenCalledWith("b1", { card: { open_web_enabled: true } }),
  );
});
