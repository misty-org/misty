import { act, fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { describe, expect, it } from "vitest";
import { api, unlinked } from "./ModeTerminal.fixture";
import { ModeTerminal, openLinkedTerminal, useModeTerminalTabs } from "./ModeTerminal";
import { receiveTerminalState } from "./terminal_live";
import { receiveTerminalClosed } from "./sessions";
import { selectHerdrClient } from "./terminal_surface";
import { modeTerminalKey } from "./terminal_store";

describe("Herdr terminal mode", () => {
  const pick = async () =>
    fireEvent.click(await screen.findByRole("button", { name: "Open folder" }));

  const menu = async (name: string, item: string) => {
    fireEvent.keyDown(screen.getByRole("button", { name }), { key: "Enter" });
    fireEvent.click(await screen.findByRole("menuitem", { name: item }));
  };

  it("shows the full project in one hover hint without moving terminal focus", async () => {
    const id = "tui-" + crypto.randomUUID();
    api.modeTabs.mockResolvedValue([{ id, folder: "/one/repo", running: true }]);
    const { container } = render(
      <TooltipProvider delayDuration={0}>
        <ModeTerminal scope="one" />
      </TooltipProvider>,
    );
    const terminal = await screen.findByText("Attached to " + id);
    terminal.tabIndex = -1;
    terminal.focus();
    const name = screen.getByText("repo");
    fireEvent.pointerMove(name, { pointerType: "mouse" });
    const tip = await screen.findByRole("tooltip");
    expect(tip.textContent).toContain("/one/repo");
    expect(container.querySelector("[title]")).toBeNull();
    expect(document.activeElement).toBe(terminal);
    expect(api.open).not.toHaveBeenCalled();
  });

  it("renames only an attached client and displays the host label with the correct project", async () => {
    const first = { id: "tui-" + crypto.randomUUID(), folder: "/one/repo", running: true };
    const second = { id: "tui-" + crypto.randomUUID(), folder: "/two/repo", running: true };
    api.modeTabs.mockResolvedValue([first, second]);
    render(<ModeTerminal scope="one" />);
    await screen.findByText("Attached to " + first.id);
    await menu("Herdr sessions", "Rename Herdr session");
    const input = screen.getByRole("textbox", { name: "Name" });
    fireEvent.change(input, { target: { value: "  Backend  " } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(screen.queryByRole("textbox")).toBeNull());
    expect(api.label).toHaveBeenCalledExactlyOnceWith("one", first.id, "Backend");
    const fresh = {
      id: first.id,
      agent: null,
      title: null,
      state: "idle" as const,
      customLabel: "Backend",
    };
    act(() => receiveTerminalState(fresh));
    expect(screen.getByText("Backend")).toBeTruthy();
    expect(JSON.stringify(sessionStorage)).not.toContain("Backend");
    await menu("Herdr sessions", "/two/repo");
    expect(screen.getByText("Attached to " + second.id)).toBeTruthy();
    expect(screen.queryByText("Backend")).toBeNull();
    await menu("Herdr sessions", "Backend, /one/repo");
    await menu("Herdr sessions", "Rename Herdr session");
    const clear = screen.getByRole("textbox", { name: "Name" });
    expect(clear.getAttribute("value")).toBe("Backend");
    fireEvent.change(clear, { target: { value: "" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(screen.queryByRole("textbox")).toBeNull());
    expect(api.label).toHaveBeenLastCalledWith("one", first.id, "");
    act(() => receiveTerminalState({ ...fresh, customLabel: null }));
    expect(screen.queryByText("Backend")).toBeNull();
    expect(api.open).not.toHaveBeenCalled();
    expect(api.close).not.toHaveBeenCalled();
    expect(api.invoke).not.toHaveBeenCalled();
  });

  it("drops an unsubmitted rename on detach, closure or Space changes", async () => {
    const id = "tui-" + crypto.randomUUID();
    api.modeTabs.mockResolvedValue([{ id, folder: "", running: true }]);
    const view = render(<ModeTerminal scope="one" />);
    await screen.findByText("Attached to " + id);
    await menu("Herdr sessions", "Rename Herdr session");
    expect(screen.getByRole("textbox")).toBeTruthy();
    act(() => selectHerdrClient("one", id, true));
    expect(screen.queryByRole("textbox")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Reattach" }));
    await menu("Herdr sessions", "Rename Herdr session");
    act(() => receiveTerminalClosed(id));
    expect(screen.queryByRole("textbox")).toBeNull();
    api.modeTabs.mockResolvedValue([]);
    view.rerender(<ModeTerminal scope="other" />);
    await screen.findByRole("button", { name: "Start Herdr" });
    expect(api.label).not.toHaveBeenCalled();
    expect(api.open).not.toHaveBeenCalled();
    expect(api.invoke).not.toHaveBeenCalled();
  });

  it.each(["/project", ""])(
    "opens a shell for the same root and returns to its live Herdr client %s",
    async (folder) => {
      const active = { id: "tui-" + crypto.randomUUID(), folder, running: true };
      api.modeTabs.mockResolvedValue([active]);
      render(<ModeTerminal scope="one" />);
      await screen.findByText("Attached to " + active.id);
      await menu(
        "Herdr sessions",
        folder ? "New shell in this project" : "New shell in private folder",
      );
      const shell = await screen.findByText(/Attached to mode-terminal-/);
      expect(shell.getAttribute("data-cwd")).toBe(folder);
      await menu(
        "Terminal actions",
        folder ? "Open project in Herdr" : "Open private folder in Herdr",
      );
      await screen.findByText("Attached to " + active.id);
      expect(api.open).toHaveBeenCalledExactlyOnceWith(
        expect.stringMatching(/^mode-terminal-/),
        folder,
        100,
        30,
        false,
        false,
        "one",
      );
      expect(api.close).not.toHaveBeenCalled();
      expect(api.invoke).not.toHaveBeenCalled();
    },
  );

  it("never moves a shell into another project's TUI or grants access after a refusal", async () => {
    const shell = { id: "mode-terminal-one", folder: "/one", running: true };
    const other = { id: "tui-" + crypto.randomUUID(), folder: "/other", running: true };
    api.modeTabs.mockResolvedValue([shell, other]);
    render(<ModeTerminal scope="one" />);
    await screen.findByText("Attached to " + other.id);
    fireEvent.click(screen.getByRole("radio", { name: "Shells" }));
    await screen.findByText("Attached to " + shell.id);
    api.open.mockRejectedValueOnce(unlinked);
    await menu("Terminal actions", "Open project in Herdr");
    await waitFor(() =>
      expect(api.notify).toHaveBeenCalledWith({ tone: "error", message: unlinked }),
    );
    expect(api.open).toHaveBeenCalledExactlyOnceWith(
      expect.stringMatching(/^tui-/),
      "/one",
      100,
      30,
      false,
      false,
      "one",
    );
    expect(screen.getByText("Attached to " + shell.id)).toBeTruthy();
    expect(api.invoke).not.toHaveBeenCalled();
    expect(api.pick).not.toHaveBeenCalled();
  });

  it("preserves an explicit reconnect across mode switches without saving folders", async () => {
    render(<ModeTerminal scope="one" />);
    await pick();
    await screen.findByText(/Attached to/);
    const first = api.open.mock.calls[0]![0];
    act(() => receiveTerminalClosed(first));
    fireEvent.click(screen.getByRole("radio", { name: "Shells" }));
    fireEvent.click(screen.getByRole("radio", { name: "Herdr" }));
    const reconnect = await screen.findByRole("button", { name: "Reconnect" });
    expect(screen.getByText("/work/repo")).toBeTruthy();
    expect(JSON.stringify(sessionStorage)).not.toContain("/work/repo");
    expect(api.open).toHaveBeenCalledTimes(1);
    fireEvent.click(reconnect);
    await screen.findByText(/Attached to/);
    expect(api.open).toHaveBeenLastCalledWith(
      expect.stringMatching(/^tui-/),
      "/work/repo",
      100,
      30,
      false,
      false,
      "one",
    );
    expect(api.invoke).not.toHaveBeenCalled();
  });

  it("favors the shown Herdr client and requires a click before switching away from a missing one", async () => {
    const first = { id: "tui-" + crypto.randomUUID(), folder: "/one", running: true, shown: false };
    const shown = { id: "tui-" + crypto.randomUUID(), folder: "/two", running: true, shown: true };
    api.modeTabs.mockResolvedValue([first, shown]);
    const view = render(<ModeTerminal scope="one" />);
    await screen.findByText("Attached to " + shown.id);
    view.unmount();
    selectHerdrClient("one", "tui-" + crypto.randomUUID());
    render(<ModeTerminal scope="one" />);
    const resume = await screen.findByRole("button", { name: "Reattach" });
    expect(screen.getByText("Previous Herdr session unavailable")).toBeTruthy();
    expect(screen.getByText(/Reattach to \/two/)).toBeTruthy();
    expect(screen.queryByText(/Attached to/)).toBeNull();
    fireEvent.click(resume);
    expect(screen.getByText("Attached to " + shown.id)).toBeTruthy();
    expect(api.open).not.toHaveBeenCalled();
  });

  it.each(["shown", "remembered"])(
    "keeps the %s client after an inventory reorder and never falls through to another project",
    async (source) => {
      const chosen = { id: "tui-" + crypto.randomUUID(), folder: "/chosen", running: true };
      const other = { id: "tui-" + crypto.randomUUID(), folder: "/other", running: true };
      if (source === "remembered") selectHerdrClient("one", chosen.id);
      api.modeTabs
        .mockResolvedValueOnce([other, { ...chosen, shown: source === "shown" }])
        .mockResolvedValueOnce([{ ...other, shown: true }, chosen])
        .mockResolvedValueOnce([other]);
      const first = render(<ModeTerminal scope="one" />);
      await screen.findByText("Attached to " + chosen.id);
      first.unmount();
      const second = render(<ModeTerminal scope="one" />);
      await screen.findByText("Attached to " + chosen.id);
      second.unmount();
      render(<ModeTerminal scope="one" />);
      await screen.findByRole("button", { name: "Reconnect" });
      expect(screen.queryByText(/Attached to/)).toBeNull();
      expect(screen.getByText("/chosen")).toBeTruthy();
      expect(JSON.stringify(sessionStorage)).not.toContain("/chosen");
      expect(api.open).not.toHaveBeenCalled();
    },
  );

  it("starts and reconnects Herdr in the host's private folder only after explicit requests", async () => {
    render(<ModeTerminal scope="one" />);
    const start = await screen.findByRole("button", { name: "Start Herdr" });
    expect(api.open).not.toHaveBeenCalled();
    fireEvent.click(start);
    const attached = await screen.findByText(/Attached to tui-/);
    expect(attached.getAttribute("data-cwd")).toBe("");
    expect(screen.getByText("Misty terminal")).toBeTruthy();
    const first = api.open.mock.calls[0]![0];
    act(() => receiveTerminalClosed(first));
    expect(api.open).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("button", { name: "Reconnect" }));
    await screen.findByText(/Attached to tui-/);
    expect(api.open).toHaveBeenCalledTimes(2);
    for (const args of api.open.mock.calls) {
      expect(args).toEqual([
        expect.stringMatching(/^tui-[a-f0-9-]{36}$/),
        "",
        100,
        30,
        false,
        false,
        "one",
      ]);
    }
    expect(api.open.mock.calls[1]?.[0]).not.toBe(first);
    expect(api.pick).not.toHaveBeenCalled();
    expect(api.invoke).not.toHaveBeenCalled();
  });

  it("checks a client opened in a second pane against native inventory before attaching", async () => {
    render(
      <>
        <ModeTerminal scope="one" />
        <ModeTerminal scope="one" />
      </>,
    );
    await waitFor(() =>
      expect(screen.getAllByRole("button", { name: "Start Herdr" })).toHaveLength(2),
    );
    api.open.mockImplementationOnce(async (id) => {
      api.modeTabs.mockResolvedValue([{ id, folder: "", running: true }]);
    });
    fireEvent.click(screen.getAllByRole("button", { name: "Start Herdr" })[0]!);
    await waitFor(() => expect(screen.getAllByText(/Attached to tui-/)).toHaveLength(2));
    expect(api.open).toHaveBeenCalledOnce();
    expect(api.modeTabs).toHaveBeenCalledTimes(3);
    expect(screen.queryByRole("button", { name: "Reconnect" })).toBeNull();
    expect(api.invoke).not.toHaveBeenCalled();
  });

  it("waits for an explicit folder choice, keeps Ctrl+B native and detaches without closing", async () => {
    render(<ModeTerminal scope="one" />);
    expect(screen.getByRole("radio", { name: "Herdr" }).getAttribute("aria-checked")).toBe("true");
    expect(api.open).not.toHaveBeenCalled();
    expect(api.pick).not.toHaveBeenCalled();
    await pick();
    const pane = await screen.findByText(/Attached to tui-/);
    const id = api.open.mock.calls[0]![0];
    expect(api.open).toHaveBeenCalledExactlyOnceWith(
      id,
      "/work/repo",
      100,
      30,
      false,
      false,
      "one",
    );
    expect(id).toMatch(/^tui-[0-9a-f-]{36}$/);
    expect(fireEvent.keyDown(pane, { key: "b", ctrlKey: true })).toBe(true);
    expect(fireEvent.keyDown(pane, { key: "v" })).toBe(true);
    expect(api.chat).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Split right" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Detach Herdr" }));
    expect(screen.queryByText(/Attached to/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Reattach" }));
    expect(screen.getByText(`Attached to ${id}`)).toBeTruthy();
    expect(api.open).toHaveBeenCalledTimes(1);
    expect(api.close).not.toHaveBeenCalled();
    expect(sessionStorage.getItem(modeTerminalKey("one"))).toBeNull();
    expect(localStorage.getItem("misty.chatTerminalTabs")).not.toContain("/work/repo");
  });

  it("reconnects only on request with a new id after Ctrl+B Q and never re-grants lost access", async () => {
    render(<ModeTerminal scope="one" />);
    await pick();
    await screen.findByText(/Attached to/);
    const first = api.open.mock.calls[0]![0];
    act(() => receiveTerminalClosed(first));
    expect(screen.queryByText(/Attached to/)).toBeNull();
    expect(api.open).toHaveBeenCalledTimes(1);
    api.open.mockRejectedValueOnce(unlinked);
    fireEvent.click(screen.getByRole("button", { name: "Reconnect" }));
    await waitFor(() =>
      expect(api.notify).toHaveBeenCalledWith({ tone: "error", message: unlinked }),
    );
    expect(api.invoke).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Reconnect" }));
    await screen.findByText(/Attached to/);
    const second = api.open.mock.calls[2]![0];
    expect(second).not.toEqual(first);
    expect(api.open).toHaveBeenLastCalledWith(second, "/work/repo", 100, 30, false, false, "one");
    expect(api.pick).toHaveBeenCalledTimes(1);
  });

  it("keeps reconnect scoped to the folder that exited when other clients are running", async () => {
    const first = { id: "tui-" + crypto.randomUUID(), folder: "/first", running: true };
    const other = { id: "tui-" + crypto.randomUUID(), folder: "/other", running: true };
    api.modeTabs.mockResolvedValue([first, other]);
    render(<ModeTerminal scope="one" />);
    await screen.findByText(`Attached to ${first.id}`);
    act(() => receiveTerminalClosed(first.id));
    expect(screen.queryByText(/Attached to/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Reconnect" }));
    await screen.findByText(/Attached to/);
    expect(api.open).toHaveBeenCalledExactlyOnceWith(
      expect.stringMatching(/^tui-/),
      "/first",
      100,
      30,
      false,
      false,
      "one",
    );
    expect(api.close).not.toHaveBeenCalled();
  });

  it("keeps native tabs separate, validates session ids and restores only live clients for this scope", async () => {
    const local = { id: "mode-terminal-live", folder: "/native", running: true };
    const herdr = { id: "tui-" + crypto.randomUUID(), folder: "/project", running: true };
    api.modeTabs.mockResolvedValue([
      { id: "tui-bad", folder: "/wrong", running: true },
      { id: "tui-" + crypto.randomUUID(), folder: "/closed", running: false },
      local,
      herdr,
    ]);
    const view = render(<ModeTerminal scope="one" />);
    await screen.findByText(`Attached to ${herdr.id}`);
    const { result } = renderHook(() => useModeTerminalTabs("one"));
    expect(result.current.tabs.map((t) => t.id)).toEqual([local.id]);
    act(() => result.current.select(local.id));
    expect(screen.getByText(`Attached to ${local.id}`)).toBeTruthy();
    fireEvent.click(screen.getByRole("radio", { name: "Herdr" }));
    await screen.findByText(`Attached to ${herdr.id}`);
    api.modeTabs.mockResolvedValueOnce([]);
    view.rerender(<ModeTerminal scope="two" />);
    await screen.findByText("Open Herdr");
    expect(api.modeTabs).toHaveBeenLastCalledWith("two");
    expect(screen.queryByText(/Attached to/)).toBeNull();
    expect(api.open).not.toHaveBeenCalled();
    expect(api.close).not.toHaveBeenCalled();
  });

  it("honors a linked project request and keeps the same live shell available across switches", async () => {
    render(<ModeTerminal scope="one" />);
    await screen.findByText("Open Herdr");
    await act(async () => {
      await openLinkedTerminal("one", "/project");
    });
    await screen.findByText(/Attached to mode-terminal-/);
    fireEvent.click(screen.getByRole("radio", { name: "Herdr" }));
    await screen.findByText("Open Herdr");
    fireEvent.click(screen.getByRole("radio", { name: "Shells" }));
    await screen.findByText(/Attached to mode-terminal-/);
    expect(api.open).toHaveBeenCalledTimes(1);
    expect(api.close).not.toHaveBeenCalled();
  });

  it("keeps a late shell launch available without taking focus back from Herdr", async () => {
    const active = { id: "tui-" + crypto.randomUUID(), folder: "", running: true };
    const shell = { id: "mode-terminal-scratch-" + crypto.randomUUID(), folder: "", running: true };
    api.modeTabs.mockResolvedValue([active, shell]);
    let finish!: () => void;
    api.open.mockImplementationOnce(() => new Promise<void>((resolve) => (finish = resolve)));
    render(<ModeTerminal scope="one" />);
    await screen.findByText("Attached to " + active.id);
    fireEvent.click(screen.getByRole("radio", { name: "Shells" }));
    const pane = await screen.findByText("Attached to " + shell.id);
    fireEvent.keyDown(pane, { key: "b", ctrlKey: true });
    fireEvent.keyDown(pane, { key: "c" });
    expect(api.open).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByRole("radio", { name: "Herdr" }));
    await screen.findByText("Attached to " + active.id);
    await act(async () => finish());
    expect(screen.getByText("Attached to " + active.id)).toBeTruthy();
    fireEvent.click(screen.getByRole("radio", { name: "Shells" }));
    await screen.findByText("Attached to " + api.open.mock.calls[0]![0]);
    expect(api.open).toHaveBeenCalledOnce();
    expect(api.invoke).not.toHaveBeenCalled();
  });

  it("does not launch after the current Space changes during the picker", async () => {
    let accept!: (entries: string[]) => void;
    api.pick.mockImplementation(
      () =>
        new Promise<string[]>((done) => {
          accept = done;
        }),
    );
    const view = render(<ModeTerminal scope="one" />);
    await pick();
    view.rerender(<ModeTerminal scope="two" />);
    await act(async () => accept(["/other"]));
    expect(api.open).not.toHaveBeenCalled();
    expect(api.invoke).not.toHaveBeenCalled();
  });

  it("aborts a grant if native scope differs from the exact requested folder", async () => {
    api.open.mockRejectedValueOnce(unlinked);
    api.invoke.mockResolvedValueOnce("/work");
    render(<ModeTerminal scope="one" />);
    await pick();
    await waitFor(() => expect(api.notify).toHaveBeenCalled());
    expect(api.invoke).toHaveBeenCalledExactlyOnceWith("space_folder_grant_scope", {
      path: "/work/repo",
    });
    expect(api.open).toHaveBeenCalledTimes(1);
    expect(screen.queryByText(/Attached to/)).toBeNull();
  });
});
