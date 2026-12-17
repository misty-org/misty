import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, it } from "vitest";
import { api } from "./ModeTerminal.fixture";
import { ModeTerminal } from "./ModeTerminal";
import { selectHerdrClient } from "./terminal_surface";

const client = (folder: string) => ({
  id: "tui-" + crypto.randomUUID(),
  folder,
  running: true,
});

it.each(["", "/work/repo"])(
  "rechecks the scoped inventory before reconnecting %s after a host restart",
  async (folder) => {
    const ended = client(folder);
    const other = { ...client("/other"), shown: true };
    const replacement = { ...client(folder), shown: true };
    selectHerdrClient("one", ended);
    api.modeTabs
      .mockResolvedValueOnce([other])
      .mockResolvedValueOnce([
        ended,
        other,
        { ...client(folder), id: "tui-paired-invalid", shown: true },
        { ...client(folder), running: false, shown: true },
        client(folder),
        replacement,
      ]);
    render(<ModeTerminal scope="one" />);
    const reconnect = await screen.findByRole("button", { name: "Reconnect" });
    expect(screen.queryByText(/Attached to/)).toBeNull();
    expect(api.modeTabs).toHaveBeenCalledTimes(1);
    fireEvent.click(reconnect);
    await screen.findByText("Attached to " + replacement.id);
    expect(api.modeTabs.mock.calls).toEqual([["one"], ["one"]]);
    expect(api.open).not.toHaveBeenCalled();
    expect(api.pick).not.toHaveBeenCalled();
    expect(api.invoke).not.toHaveBeenCalled();
  },
);

it("discards a late reconnect response after switching Spaces", async () => {
  selectHerdrClient("one", client(""));
  let release!: () => void;
  api.modeTabs.mockResolvedValueOnce([]).mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        release = () => resolve([]);
      }),
  );
  const view = render(<ModeTerminal scope="one" />);
  fireEvent.click(await screen.findByRole("button", { name: "Reconnect" }));
  view.rerender(<ModeTerminal scope="two" />);
  await screen.findByRole("button", { name: "Start Herdr" });
  await act(async () => release());
  expect(api.open).not.toHaveBeenCalled();
  expect(api.invoke).not.toHaveBeenCalled();
});

it("requires a successful scope check before trying to reopen a lost client", async () => {
  selectHerdrClient("one", client("/work/repo"));
  api.modeTabs.mockResolvedValueOnce([]).mockRejectedValueOnce(new Error("Host unavailable"));
  render(<ModeTerminal scope="one" />);
  fireEvent.click(await screen.findByRole("button", { name: "Reconnect" }));
  await waitFor(() =>
    expect(api.notify).toHaveBeenCalledWith({ tone: "error", message: "Host unavailable" }),
  );
  expect(api.open).not.toHaveBeenCalled();
  expect(api.invoke).not.toHaveBeenCalled();
});
