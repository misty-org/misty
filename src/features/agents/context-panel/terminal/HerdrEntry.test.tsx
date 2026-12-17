import { StrictMode, useState } from "react";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { TerminalTitleSlot, TooltipProvider } from "@misty/ui";
import { afterEach, expect, it, vi } from "vitest";
import { api, unlinked } from "./ModeTerminal.fixture";
import { ModeTerminal } from "./ModeTerminal";
import { selectHerdrClient, selectTerminalSurface, useTerminalSurface } from "./terminal_surface";
import { receiveTerminalClosed } from "./sessions";
import * as measurement from "./herdr_launch_grid";

afterEach(() => vi.restoreAllMocks());

function Entry({ scope = "one" }: { scope?: string }) {
  const [titleSlot, setSlot] = useState<HTMLDivElement | null>(null);
  return (
    <TooltipProvider>
      <header>
        <TerminalTitleSlot ref={setSlot} />
      </header>
      <ModeTerminal scope={scope} titleSlot={titleSlot} workbenchAction={<span>Carry over</span>} />
    </TooltipProvider>
  );
}

const client = () => ({ id: "tui-" + crypto.randomUUID(), folder: "/repo", running: true });

it("starts the first PTY with the measured portaled stage grid", async () => {
  const measured = vi
    .spyOn(measurement, "initialHerdrGrid")
    .mockResolvedValue({ cols: 154, rows: 51, pixels: { width: 1232, height: 816 } });
  const { container } = render(<Entry />);
  await screen.findByText(/^Attached to tui-/);
  const stage = container.querySelector("[data-herdr-portaled] > [data-herdr-stage]");
  expect(stage).toBeTruthy();
  expect(measured).toHaveBeenCalledExactlyOnceWith(stage);
  expect(api.open).toHaveBeenCalledExactlyOnceWith(
    expect.stringMatching(/^tui-/),
    "",
    154,
    51,
    false,
    false,
    "one",
    { width: 1232, height: 816 },
  );
});

it("does not create an orphaned PTY after leaving the Space during font loading", async () => {
  let finish!: (grid: { cols: number; rows: number }) => void;
  const measured = vi.spyOn(measurement, "initialHerdrGrid").mockImplementation(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  const { unmount } = render(<Entry />);
  await waitFor(() => expect(measured).toHaveBeenCalledOnce());
  unmount();
  await act(async () => finish({ cols: 156, rows: 63 }));
  expect(api.open).not.toHaveBeenCalled();
});

it.each([true, false])(
  "measures again after an exact folder grant and checks the Space is still current (%s)",
  async (current) => {
    const folder = "/work/repo";
    api.open.mockRejectedValueOnce(unlinked);
    api.invoke.mockResolvedValueOnce(folder).mockResolvedValueOnce(folder);
    let finish!: () => void;
    const pixels = { width: 1160, height: 752 };
    const measured = vi
      .spyOn(measurement, "initialHerdrGrid")
      .mockResolvedValueOnce({ cols: 83, rows: 22 })
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            finish = () => resolve({ cols: 145, rows: 47, pixels });
          }),
      );
    const { container } = render(<ModeTerminal scope="one" />);
    fireEvent.click(await screen.findByRole("button", { name: "Open folder" }));
    await waitFor(() => expect(measured).toHaveBeenCalledTimes(2));
    expect(measured).toHaveBeenLastCalledWith(container.querySelector("[data-herdr-stage]"));
    expect(api.invoke).toHaveBeenLastCalledWith("space_folder_grant", {
      account: "account",
      space: "personal",
      path: folder,
    });
    expect(api.open).toHaveBeenCalledTimes(1);
    const id = api.open.mock.calls[0]![0];
    expect(api.open).toHaveBeenCalledWith(id, folder, 83, 22, false, false, "one");
    if (!current) api.space.mockReturnValue("other");
    await act(async () => finish());
    expect(api.open).toHaveBeenCalledTimes(current ? 2 : 1);
    if (current)
      expect(api.open).toHaveBeenLastCalledWith(id, folder, 145, 47, false, false, "one", pixels);
  },
);

it("enters Herdr directly in the private root, with the controls in the title row", async () => {
  render(
    <StrictMode>
      <Entry />
    </StrictMode>,
  );
  await screen.findByText(/^Attached to tui-/);
  expect(api.open).toHaveBeenCalledExactlyOnceWith(
    expect.stringMatching(/^tui-/),
    "",
    100,
    30,
    false,
    false,
    "one",
  );
  expect(api.pick).not.toHaveBeenCalled();
  expect(screen.queryByText("Open Herdr")).toBeNull();
  expect(document.querySelector('[data-slot="terminal-workspace-bar"]')).toBeNull();
  const title = within(screen.getByRole("banner"));
  expect(title.getByText("Carry over")).toBeTruthy();
  expect(title.getByRole("button", { name: "Herdr sessions" })).toBeTruthy();
  fireEvent.click(title.getByRole("button", { name: "Switch to Shells" }));
  await screen.findByText("Open a local terminal");
  expect(title.queryByText("Carry over")).toBeNull();
  expect(api.close).not.toHaveBeenCalled();
});

it("prefers the visible live client and respects Ctrl+B Q without respawning", async () => {
  const shown = { ...client(), shown: true };
  api.modeTabs.mockResolvedValue([client(), shown]);
  render(<Entry />);
  await screen.findByText("Attached to " + shown.id);
  act(() => receiveTerminalClosed(shown.id));
  await screen.findByText("Herdr client disconnected");
  expect(api.open).not.toHaveBeenCalled();
});

it("keeps a detached client in the background until reattached", async () => {
  const live = client();
  selectHerdrClient("one", live, true);
  api.modeTabs.mockResolvedValue([live]);
  render(<Entry />);
  fireEvent.click(await screen.findByRole("button", { name: "Reattach" }));
  await screen.findByText("Attached to " + live.id);
  expect(api.open).not.toHaveBeenCalled();
});

it("presents a persistent error and rechecks the host on retry", async () => {
  api.open.mockRejectedValueOnce(
    new Error("The running Misty host needs an update to start Herdr or a private shell."),
  );
  render(<Entry />);
  await screen.findByText(/local host needs an update/);
  expect(api.open).toHaveBeenCalledOnce();
  expect(api.notify).not.toHaveBeenCalled();
  const recovered = client();
  api.modeTabs.mockResolvedValue([recovered]);
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  await screen.findByText("Attached to " + recovered.id);
  expect(api.open).toHaveBeenCalledOnce();
});

it("ignores an old Space's inventory after switching Spaces", async () => {
  let finish!: (value: unknown[]) => void;
  const pending = new Promise<unknown[]>((resolve) => {
    finish = resolve;
  });
  const live = client();
  api.modeTabs.mockImplementation((scope) => (scope === "one" ? pending : Promise.resolve([live])));
  const { rerender } = render(<Entry />);
  await waitFor(() => expect(api.modeTabs).toHaveBeenCalledWith("one"));
  rerender(<Entry scope="two" />);
  await screen.findByText("Attached to " + live.id);
  await act(async () => {
    finish([]);
    await pending;
  });
  expect(api.open).not.toHaveBeenCalled();
  expect(useTerminalSurface.getState().one).toBeUndefined();
});

it("shares a pending private launch across overlapping views of the same Space", async () => {
  let finish!: () => void;
  const pending = new Promise<void>((resolve) => {
    finish = resolve;
  });
  api.open.mockReturnValue(pending);
  render(
    <>
      <Entry />
      <Entry />
    </>,
  );
  await waitFor(() => expect(api.open).toHaveBeenCalledOnce());
  await act(async () => {
    finish();
    await pending;
  });
  expect(api.open).toHaveBeenCalledOnce();
  expect(screen.getAllByText(/^Attached to tui-/).length).toBeGreaterThan(0);
});

it.each(["/one", ""])(
  "measures the portaled destination before switching a shell to Herdr in %s",
  async (folder) => {
    const measured = vi
      .spyOn(measurement, "initialHerdrGrid")
      .mockResolvedValue({ cols: 145, rows: 44 });
    const shell = { id: "mode-terminal-one", folder, running: true };
    api.modeTabs.mockResolvedValue([shell]);
    selectTerminalSurface("one", "shells");
    const { container } = render(<Entry />);
    await screen.findByText("Attached to " + shell.id);
    const stage = container.querySelector("[data-herdr-portaled] > [data-herdr-measure]");
    expect(stage).toBeTruthy();
    fireEvent.keyDown(screen.getByRole("button", { name: "Terminal actions" }), { key: "Enter" });
    fireEvent.click(
      await screen.findByRole("menuitem", {
        name: folder ? "Open project in Herdr" : "Open private folder in Herdr",
      }),
    );
    await waitFor(() =>
      expect(api.open).toHaveBeenCalledExactlyOnceWith(
        expect.stringMatching(/^tui-/),
        folder,
        145,
        44,
        false,
        false,
        "one",
      ),
    );
    expect(measured).toHaveBeenCalledExactlyOnceWith(stage);
    expect(api.pick).not.toHaveBeenCalled();
  },
);

it("cancels opening a shell's project after leaving the Space while measuring", async () => {
  let finish!: (grid: { cols: number; rows: number }) => void;
  const measured = vi.spyOn(measurement, "initialHerdrGrid").mockImplementation(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  const shell = { id: "mode-terminal-one", folder: "/one", running: true };
  api.modeTabs.mockResolvedValue([shell]);
  selectTerminalSurface("one", "shells");
  const { unmount } = render(<Entry />);
  await screen.findByText("Attached to " + shell.id);
  fireEvent.keyDown(screen.getByRole("button", { name: "Terminal actions" }), { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Open project in Herdr" }));
  await waitFor(() => expect(measured).toHaveBeenCalledOnce());
  unmount();
  await act(async () => finish({ cols: 140, rows: 44 }));
  expect(api.open).not.toHaveBeenCalled();
});
