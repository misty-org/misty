import { act, fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { describe, expect, it } from "vitest";
import { api, unlinked } from "./ModeTerminal.fixture";
import { ModeTerminal, openLinkedTerminal, useModeTerminalTabs } from "./ModeTerminal";
import { modeTerminalKey, useTerminalStore } from "./terminal_store";
import { receiveTerminalState } from "./terminal_live";

const open = () => fireEvent.click(screen.getByRole("button", { name: "Open folder" }));

it("only offers paired computers inside the active account's Personal workspace", async () => {
  const workspace = (space: string | null, account = "account") => (
    <ModeTerminal scope={JSON.stringify([account, "profile", "window", space])} />
  );
  api.signedIn.mockReturnValue(true);
  const view = render(workspace(null));
  const choose = () => screen.queryByRole("button", { name: "Choose computer" });
  expect(choose()).toBeTruthy();
  expect(api.open).not.toHaveBeenCalled();
  view.rerender(workspace("space"));
  expect(choose()).toBeNull();
  view.rerender(workspace(null, "different-account"));
  expect(choose()).toBeNull();
  api.signedIn.mockReturnValue(false);
  view.rerender(workspace(null));
  await screen.findByRole("button", { name: "Open folder" });
  expect(choose()).toBeNull();
});

describe("Native shells", () => {
  it("hints at supported Shells shortcuts without moving focus or sending a key", async () => {
    const { container } = render(
      <TooltipProvider delayDuration={0}>
        <ModeTerminal floating scope="one" />
      </TooltipProvider>,
    );
    open();
    const terminal = await screen.findByText(/Attached to/);
    terminal.tabIndex = -1;
    terminal.focus();
    const split = screen.getByRole("button", { name: "Split right" });
    fireEvent.pointerMove(split, { pointerType: "mouse" });
    const tip = await screen.findByRole("tooltip");
    expect(tip.textContent).toContain("Split right");
    expect(tip.textContent).toContain("Ctrl+B V");
    expect(container.querySelector("[title]")).toBeNull();
    expect(document.activeElement).toBe(terminal);
    expect(api.open).toHaveBeenCalledTimes(1);
  });

  it("starts a private shell on request, then splits and reopens without asking for a project", async () => {
    render(<ModeTerminal floating scope="space" />);
    expect(api.open).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "New terminal" }));
    const attached = await screen.findByText(/Attached to mode-terminal-scratch-/);
    expect(attached.getAttribute("data-cwd")).toBe("");
    expect(screen.getByText("Misty terminal")).toBeTruthy();
    expect(screen.getByRole("tab", { name: "Misty terminal" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Split right" }));
    await waitFor(() =>
      expect(screen.getAllByText(/Attached to mode-terminal-scratch-/)).toHaveLength(2),
    );
    fireEvent.click(screen.getByRole("button", { name: "New terminal" }));
    await waitFor(() => expect(api.open).toHaveBeenCalledTimes(3));
    const ids = new Set<string>();
    for (const args of api.open.mock.calls) {
      expect(args).toEqual([
        expect.stringMatching(/^mode-terminal-scratch-[a-f0-9-]{36}$/),
        "",
        100,
        30,
        false,
        false,
        "space",
      ]);
      ids.add(args[0]);
    }
    expect(ids.size).toBe(3);
    expect(api.pick).not.toHaveBeenCalled();
    expect(api.invoke).not.toHaveBeenCalled();
  });

  it("reactivates a restored scratch tab without a new process or project grant", async () => {
    const id = "mode-terminal-scratch-" + crypto.randomUUID();
    api.modeTabs.mockResolvedValue([{ id, folder: "", running: true }]);
    render(<ModeTerminal scope="one" />);
    await screen.findByText("Open Herdr");
    fireEvent.click(screen.getByRole("radio", { name: "Shells" }));
    const attached = await screen.findByText(`Attached to ${id}`);
    expect(attached.getAttribute("data-cwd")).toBe("");
    expect(screen.getByText("Misty terminal")).toBeTruthy();
    act(() => receiveTerminalState({ id, agent: "codex", state: "idle", title: "private" }));
    expect(api.chat).not.toHaveBeenCalled();
    expect(screen.getByRole("radio", { name: "Chat" }).hasAttribute("disabled")).toBe(true);
    expect(api.open).not.toHaveBeenCalled();
    expect(api.pick).not.toHaveBeenCalled();
    expect(api.invoke).not.toHaveBeenCalled();
  });

  it("never falls back to granting a real folder after a scratch host error", async () => {
    api.open.mockRejectedValueOnce(unlinked);
    render(<ModeTerminal floating scope="space" />);
    fireEvent.click(screen.getByRole("button", { name: "New terminal" }));
    await waitFor(() =>
      expect(api.notify).toHaveBeenCalledWith({ tone: "error", message: unlinked }),
    );
    expect(api.pick).not.toHaveBeenCalled();
    expect(api.invoke).not.toHaveBeenCalled();
    expect(screen.queryByText(/Attached to/)).toBeNull();
  });

  it("uses the verified idle pane for Auto, keeps manual choices local and returns prompts to the terminal", async () => {
    render(<ModeTerminal floating scope="space" />);
    open();
    await screen.findByText(/Attached to/);
    const id = api.open.mock.calls[0]![0];
    const session = { id, agent: "codex", state: "idle" as const, title: "code" };
    api.chat.mockResolvedValue({
      engine: "codex",
      title: "Check tests",
      messages: [{ role: "user", text: "Last saved message" }],
    });
    expect(api.chat).not.toHaveBeenCalled();
    act(() => receiveTerminalState(session));
    await screen.findByText("Last saved message");
    expect(api.chat).toHaveBeenCalledWith("space", id);
    fireEvent.click(screen.getByRole("button", { name: "Back to terminal" }));
    expect(screen.queryByText("Last saved message")).toBeNull();
    act(() => receiveTerminalState({ ...session, state: "working" }));
    await waitFor(() =>
      expect(screen.getByRole("radio", { name: "Chat" }).hasAttribute("disabled")).toBe(false),
    );
    expect(screen.queryByText("Last saved message")).toBeNull();
    fireEvent.click(screen.getByRole("radio", { name: "Chat" }));
    expect(screen.getByText("Last saved message")).toBeTruthy();
    act(() => receiveTerminalState({ ...session, state: "blocked" }));
    expect(screen.queryByText("Last saved message")).toBeNull();
    expect(screen.getByText(/Attached to/)).toBeTruthy();
    expect(api.open).toHaveBeenCalledTimes(1);
    expect(api.close).not.toHaveBeenCalled();
  });

  it("never borrows an unsupported, wrong-agent or departed pane's transcript", async () => {
    const view = render(<ModeTerminal floating scope="space" />);
    open();
    await screen.findByText(/Attached to/);
    const id = api.open.mock.calls[0]![0];
    const session = { id, agent: "codex", state: "idle" as const, title: "same" };
    act(() => receiveTerminalState({ ...session, agent: "unsupported" }));
    expect(api.chat).not.toHaveBeenCalled();
    const data = {
      engine: "claude",
      title: "Private",
      messages: [{ role: "assistant", text: "not yours" }],
    };
    api.chat.mockResolvedValueOnce(data);
    await act(async () => receiveTerminalState(session));
    expect(screen.queryByText("not yours")).toBeNull();
    let resolve!: (data: unknown) => void;
    api.chat.mockReturnValueOnce(
      new Promise((done) => {
        resolve = done;
      }),
    );
    act(() => receiveTerminalState({ ...session, title: "other" }));
    view.rerender(<ModeTerminal floating scope="two" />);
    await act(async () => resolve({ ...data, engine: "codex" }));
    expect(screen.queryByText("not yours")).toBeNull();
    expect(api.open).toHaveBeenCalledTimes(1);
  });
  it("routes the prefix only in the active terminal, leaving copy mode's page shortcuts alone", async () => {
    render(<ModeTerminal floating scope="space" />);
    open();
    const pane = await screen.findByText(/Attached to/);
    fireEvent.keyDown(pane, { key: "b", ctrlKey: true });
    fireEvent.keyDown(pane, { key: "[" });
    expect(pane.dataset.terminalCopy).toBe("true");
    fireEvent.keyDown(pane, { key: "b", ctrlKey: true });
    fireEvent.keyDown(pane, { key: "v" });
    fireEvent.click(screen.getByRole("button", { name: "Exit copy mode" }));
    expect(pane.dataset.terminalCopy).toBeUndefined();
    expect(api.open).toHaveBeenCalledTimes(1);
  });
  it("clears a pending prefix when focus leaves a shell", async () => {
    render(<ModeTerminal floating scope="space" />);
    open();
    const pane = await screen.findByText(/Attached to/);
    fireEvent.keyDown(pane, { key: "b", ctrlKey: true });
    fireEvent.blur(pane, { relatedTarget: document.body });
    expect(fireEvent.keyDown(pane, { key: "c" })).toBe(true);
    expect(api.open).toHaveBeenCalledOnce();
  });
  it("starts a new PTY per requested split, zooms, detaches and restores without spawning", async () => {
    render(<ModeTerminal floating scope="space" />);
    open();
    await screen.findByText(/Attached to/);
    const chord = (key: string) => {
      const pane = screen.getAllByText(/Attached to/).at(-1)!;
      fireEvent.keyDown(pane, { key: "b", ctrlKey: true });
      fireEvent.keyDown(pane, { key });
    };
    fireEvent.click(screen.getByRole("button", { name: "Split right" }));
    await waitFor(() => expect(screen.getAllByText(/Attached to/)).toHaveLength(2));
    chord("-");
    await waitFor(() => expect(screen.getAllByText(/Attached to/)).toHaveLength(3));
    const seams = screen.getAllByLabelText("Resize terminal panes");
    expect(seams).toHaveLength(2);
    expect(
      seams.map((line) => (line.classList.contains("w-px") ? "vertical" : "horizontal")).sort(),
    ).toEqual(["horizontal", "vertical"]);
    for (const seam of seams) expect(seam.classList.contains("bg-charcoal-border")).toBe(true);
    expect(document.querySelectorAll("[data-terminal-pane-bar]")).toHaveLength(3);
    for (const pane of document.querySelectorAll("[data-terminal-pane]")) {
      expect(pane.className).not.toMatch(/rounded|border/);
      expect(pane.querySelectorAll('[data-slot="terminal-pane-mark"]')).toHaveLength(1);
      expect(
        pane.querySelector('[data-terminal-pane-bar] + [data-orientation="horizontal"]'),
      ).toBeTruthy();
    }
    expect(api.pick).toHaveBeenCalledTimes(1);
    expect(api.open).toHaveBeenCalledTimes(3);
    expect(new Set(api.open.mock.calls.map(([id]) => id)).size).toBe(3);
    chord("z");
    expect(screen.getAllByText(/Attached to/)).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: "Restore panes" }));
    chord("q");
    expect(screen.queryByText(/Attached to/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Reattach" }));
    expect(screen.getAllByText(/Attached to/)).toHaveLength(3);
    expect(api.open).toHaveBeenCalledTimes(3);
    expect(api.close).not.toHaveBeenCalled();
  });

  it("recovers split geometry from native-confirmed live IDs only after reload", async () => {
    const view = render(<ModeTerminal floating scope="one" />);
    open();
    await screen.findByText(/Attached to/);
    fireEvent.click(screen.getByRole("button", { name: "Split right" }));
    await waitFor(() => expect(screen.getAllByText(/Attached to/)).toHaveLength(2));
    const saved = sessionStorage.getItem(modeTerminalKey("one"));
    expect(saved).toContain("horizontal");
    expect(saved).not.toContain("/work");
    const entries = api.open.mock.calls.map(([id, folder]) => ({ id, folder, running: true }));
    view.unmount();
    useTerminalStore.setState({ tabsByChat: {}, activeByChat: {} });
    api.modeTabs.mockResolvedValueOnce(entries);
    const restored = render(<ModeTerminal floating scope="one" />);
    await screen.findByLabelText("Resize terminal panes");
    expect(screen.getAllByText(/Attached to/)).toHaveLength(2);
    restored.unmount();
    useTerminalStore.setState({ tabsByChat: {}, activeByChat: {} });
    api.modeTabs.mockResolvedValueOnce(entries.slice(1));
    render(<ModeTerminal floating scope="one" />);
    await screen.findByText(`Attached to ${entries[1]!.id}`);
    expect(screen.queryByLabelText("Resize terminal panes")).toBeNull();
    expect(api.open).toHaveBeenCalledTimes(2);
  });

  it("keeps the surviving PTY when the original closes and keeps the view if native close fails", async () => {
    render(<ModeTerminal floating scope="one" />);
    open();
    await screen.findByText(/Attached to/);
    fireEvent.click(screen.getByRole("button", { name: "Split down" }));
    await waitFor(() => expect(screen.getAllByText(/Attached to/)).toHaveLength(2));
    api.confirm.mockResolvedValue(true);
    api.close.mockRejectedValueOnce("Access denied.");
    fireEvent.click(screen.getAllByRole("button", { name: "Close pane" })[0]!);
    await waitFor(() =>
      expect(api.notify).toHaveBeenCalledWith({ message: "Access denied.", tone: "error" }),
    );
    expect(screen.getAllByText(/Attached to/)).toHaveLength(2);
    fireEvent.click(screen.getAllByRole("button", { name: "Close pane" })[0]!);
    await waitFor(() => expect(screen.getAllByText(/Attached to/)).toHaveLength(1));
    expect(screen.getByText(`Attached to ${api.open.mock.calls[1]![0]}`)).toBeTruthy();
    expect(api.open).toHaveBeenCalledTimes(2);
  });

  it("does not link a folder on a failed split or sidebar open", async () => {
    render(<ModeTerminal floating scope="one" />);
    open();
    await screen.findByText(/Attached to/);
    api.open.mockRejectedValue(unlinked);
    fireEvent.click(screen.getByRole("button", { name: "Split right" }));
    await waitFor(() =>
      expect(api.notify).toHaveBeenCalledWith({ tone: "error", message: unlinked }),
    );
    await expect(openLinkedTerminal("one", "/other")).rejects.toEqual(unlinked);
    expect(screen.getAllByText(/Attached to/)).toHaveLength(1);
    expect(api.invoke).not.toHaveBeenCalled();
    expect(api.pick).toHaveBeenCalledTimes(1);
  });

  it("reports a waiting background pane and names the active one from the host", async () => {
    render(<ModeTerminal floating scope="one" />);
    open();
    await screen.findByText(/Attached to/);
    fireEvent.click(screen.getByRole("button", { name: "Split right" }));
    await waitFor(() => expect(screen.getAllByText(/Attached to/)).toHaveLength(2));
    const { result } = renderHook(() => useModeTerminalTabs("one"));
    const [first, second] = api.open.mock.calls.map(([id]) => id);
    act(() => {
      receiveTerminalState({ id: first, agent: "codex", state: "blocked", title: null });
      receiveTerminalState({
        id: second,
        agent: "claude",
        state: "working",
        title: "script",
        customLabel: "Preview",
      });
    });
    expect(result.current.tabs[0]).toMatchObject({
      title: "Preview",
      focusedId: second,
      paneIds: [first, second],
      state: "blocked",
      waiting: 1,
    });
    expect(screen.getByRole("tab", { name: "Preview, /work/repo" })).toBeTruthy();
  });

  it("recovers tracked mode tabs after a renderer reload without adopting legacy sessions", async () => {
    api.modeTabs.mockResolvedValueOnce([
      { id: "terminal-chat", folder: "/legacy", running: true },
      { id: "mode-terminal-closed", folder: "/closed", running: false },
      { id: "mode-terminal-live", folder: "/project", running: true },
    ]);
    render(<ModeTerminal floating scope="space" />);
    await screen.findByText("Attached to mode-terminal-live");
    expect(api.modeTabs).toHaveBeenCalledExactlyOnceWith("space");
    expect(useTerminalStore.getState().tabsByChat[modeTerminalKey("space")]).toEqual([
      { id: "mode-terminal-live", folder: "/project" },
    ]);
    expect(api.open).not.toHaveBeenCalled();
  });

  it("lists and selects only tabs belonging to the requested scope", () => {
    const store = useTerminalStore.getState();
    store.reopenTab(modeTerminalKey("one"), "a", "/work/one");
    store.reopenTab(modeTerminalKey("one"), "b", "/work/two");
    store.reopenTab(modeTerminalKey("two"), "c", "/private/three");
    const { result } = renderHook(() => useModeTerminalTabs("one"));
    expect(result.current.tabs.map((tab) => tab.title)).toEqual(["one", "two"]);
    expect(result.current.activeId).toBe("b");
    act(() => result.current.select("c"));
    expect(result.current.activeId).toBe("b");
    act(() => result.current.select("a"));
    expect(result.current.activeId).toBe("a");
    expect(localStorage.getItem("misty.chatTerminalTabs")).not.toContain("/private");
  });

  it("does not launch when the active Space changed during native confirmation", async () => {
    api.open.mockRejectedValueOnce(unlinked);
    api.invoke.mockResolvedValueOnce("/work/repo").mockImplementationOnce(async () => {
      api.space.mockReturnValue("another-space");
      return "/work/repo";
    });
    render(<ModeTerminal floating scope="personal" />);
    open();
    await waitFor(() => expect(api.invoke).toHaveBeenCalledTimes(2));
    expect(api.open).toHaveBeenCalledTimes(1);
    expect(screen.queryByText(/Attached to/)).toBeNull();
  });

  it("only opens on request and reattaches within the original scope", async () => {
    const view = render(<ModeTerminal floating scope="personal" />);
    expect(api.pick).not.toHaveBeenCalled();
    expect(api.open).not.toHaveBeenCalled();
    open();
    await screen.findByText(/Attached to/);
    const id = api.open.mock.calls[0]![0];
    expect(id).toMatch(/^mode-terminal-/);
    expect(api.open).toHaveBeenCalledExactlyOnceWith(
      id,
      "/work/repo",
      100,
      30,
      false,
      false,
      "personal",
    );
    expect(api.invoke).not.toHaveBeenCalled();
    view.rerender(<ModeTerminal floating scope="space" />);
    expect(screen.queryByText(/Attached to/)).toBeNull();
    view.rerender(<ModeTerminal floating scope="personal" />);
    expect(screen.getByText(`Attached to ${id}`)).toBeTruthy();
    expect(api.open).toHaveBeenCalledTimes(1);
    expect(api.close).not.toHaveBeenCalled();

    api.confirm.mockResolvedValueOnce(true);
    fireEvent.click(screen.getByRole("button", { name: "Close repo" }));
    await waitFor(() => expect(api.close).toHaveBeenCalledExactlyOnceWith(id));
    expect(api.open).toHaveBeenCalledTimes(1);
    expect(screen.queryByText(/Attached to/)).toBeNull();
  });

  it("asks native before linking an unlinked project, then opens it with the same id", async () => {
    api.open.mockRejectedValueOnce(unlinked);
    api.invoke.mockResolvedValueOnce("/work/repo").mockResolvedValueOnce("/work/repo");
    render(<ModeTerminal floating scope="personal" />);
    open();
    await screen.findByText(/Attached to/);
    expect(api.invoke.mock.calls).toEqual([
      ["space_folder_grant_scope", { path: "/work/repo" }],
      ["space_folder_grant", { account: "account", space: "personal", path: "/work/repo" }],
    ]);
    expect(api.open.mock.calls[1]).toEqual(api.open.mock.calls[0]);
  });

  it("never grants the parent of the chosen directory", async () => {
    api.pick.mockResolvedValueOnce(["/work/repo.test"]);
    api.open.mockRejectedValueOnce(unlinked);
    api.invoke.mockResolvedValueOnce("/work");
    render(<ModeTerminal floating scope="space" />);
    open();
    await waitFor(() => expect(api.notify).toHaveBeenCalled());
    expect(api.invoke).toHaveBeenCalledExactlyOnceWith("space_folder_grant_scope", {
      path: "/work/repo.test",
    });
    expect(api.open).toHaveBeenCalledTimes(1);
    expect(screen.queryByText(/Attached to/)).toBeNull();
  });

  it("does not launch in a different directory returned by the native dialog", async () => {
    api.open.mockRejectedValueOnce(unlinked);
    api.invoke.mockResolvedValueOnce("/work/repo").mockResolvedValueOnce("/different");
    render(<ModeTerminal floating scope="space" />);
    open();
    await waitFor(() => expect(api.notify).toHaveBeenCalled());
    expect(api.open).toHaveBeenCalledTimes(1);
    expect(screen.queryByText(/Attached to/)).toBeNull();
  });

  it("discards a folder selection that resolves after leaving its scope", async () => {
    const view = render(<ModeTerminal floating scope="space" />);
    open();
    view.rerender(<ModeTerminal floating scope="personal" />);
    await Promise.resolve();
    expect(api.open).not.toHaveBeenCalled();
  });

  it("does not offer a native shell in the browser", () => {
    api.desktop.mockReturnValue(false);
    render(<ModeTerminal floating scope="personal" />);
    expect(screen.queryByRole("button")).toBeNull();
    expect(api.open).not.toHaveBeenCalled();
  });
});

it("opens Herdr-style shortcut help without starting a command, then gives keys back to Shells", async () => {
  render(<ModeTerminal floating scope="one" />);
  fireEvent.click(screen.getByRole("button", { name: "New terminal" }));
  const pane = await screen.findByText(/Attached to/);
  fireEvent.keyDown(pane, { key: "b", ctrlKey: true });
  fireEvent.keyDown(pane, { key: "?", shiftKey: true });
  const help = screen.getByRole("dialog", { name: "Terminal shortcuts" });
  expect(help.textContent).toContain("Switch terminal");
  fireEvent.keyDown(help, { key: "Escape" });
  expect(screen.queryByRole("dialog", { name: "Terminal shortcuts" })).toBeNull();
  expect(fireEvent.keyDown(pane, { key: "w" })).toBe(true);
  expect(fireEvent.keyDown(pane, { key: "g" })).toBe(true);
  expect(api.open).toHaveBeenCalledTimes(1);
  expect(api.close).not.toHaveBeenCalled();
  expect(api.invoke).not.toHaveBeenCalled();
});
