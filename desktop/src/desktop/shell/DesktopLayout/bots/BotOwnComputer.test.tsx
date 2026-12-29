import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { BotOwnComputer } from "./BotOwnComputer";
import { makeBot } from "./bots.test_support";
import type { BotComputer } from "./use_computers";

const mocks = vi.hoisted(() => ({
  state: vi.fn(),
  prepare: vi.fn(),
  reset: vi.fn(),
  save: vi.fn(),
}));
vi.mock("@/native/bot_computer", () => ({
  botComputerState: mocks.state,
  prepareBotComputer: mocks.prepare,
  resetBotComputer: mocks.reset,
}));
vi.mock("./bot_cards", () => ({ saveBotChange: mocks.save }));

const here = { id: "mini", name: "Mac mini", here: true, online: true, engines: [] } as BotComputer;
const state = (more: object = {}) => ({
  available: true,
  reason: "",
  state: "stopped",
  bytes: 2_000_000_000,
  got_bytes: 0,
  download_bytes: 900_000_000,
  taken_over: false,
  ...more,
});

beforeEach(() => {
  vi.clearAllMocks();
  mocks.state.mockResolvedValue(state());
  mocks.reset.mockResolvedValue({});
  mocks.save.mockResolvedValue(undefined);
});
afterEach(cleanup);

it("says why this computer can't, and can still be turned off there", async () => {
  mocks.state.mockResolvedValue(
    state({ available: false, reason: "Not on Intel Macs.", bytes: 0 }),
  );
  const { rerender } = render(<BotOwnComputer bot={makeBot()} computer={here} />);
  expect(await screen.findByText("Not on Intel Macs.")).toBeTruthy();
  const flip = () => screen.getByRole<HTMLButtonElement>("switch", { name: "Own computer" });
  expect(flip().disabled).toBe(true);
  rerender(<BotOwnComputer bot={makeBot({ card: { own_computer: true } })} computer={here} />);
  expect(flip().disabled).toBe(false);
});

it("leaves the part out of the card when it is turned off", async () => {
  const bot = makeBot({ card: { own_computer: true } });
  render(<BotOwnComputer bot={bot} computer={here} />);
  fireEvent.click(screen.getByRole("switch", { name: "Own computer" }));
  await waitFor(() => expect(mocks.save).toHaveBeenCalled());
  expect(JSON.stringify(mocks.save.mock.calls[0]![1])).toBe('{"card":{}}');
  expect(mocks.prepare).not.toHaveBeenCalled();
});

it("asks before it erases the computer", async () => {
  render(<BotOwnComputer bot={makeBot({ card: { own_computer: true } })} computer={here} />);
  expect(await screen.findByText(/^Off, /)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Reset" }));
  expect(mocks.reset).not.toHaveBeenCalled();
  const dialog = await screen.findByRole("alertdialog");
  fireEvent.click([...dialog.querySelectorAll("button")].find((it) => it.textContent === "Reset")!);
  await waitFor(() => expect(mocks.reset).toHaveBeenCalledWith("b1"));
});

it("asks nothing about a computer that is somewhere else", () => {
  render(
    <BotOwnComputer
      bot={makeBot({ card: { own_computer: true } })}
      computer={{ ...here, here: false }}
    />,
  );
  expect(mocks.state).not.toHaveBeenCalled();
  expect(screen.queryByRole("button", { name: "Reset" })).toBeNull();
});
