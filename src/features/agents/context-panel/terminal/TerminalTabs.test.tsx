import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { api } from "./ModeTerminal.fixture";
import { ModeTerminal } from "./ModeTerminal";
import { modeTerminalKey, useTerminalStore } from "./terminal_store";
import { recoverModeTabs, reorderModeTab } from "./mode_sessions";

const chat = modeTerminalKey("one");
const other = modeTerminalKey("two");
const kept = ["a", "b", "c"].map((letter) => ({
  id: "mode-terminal-" + letter,
  folder: "/work/" + letter,
  running: true,
  shown: true,
  title: null,
}));
const state = useTerminalStore.getState;
const order = () => state().tabsByChat[chat]?.map((t) => t.id);
afterEach(() => vi.unstubAllGlobals());

it("moves background tabs by keyboard and restores the order and active PTY within its scope", () => {
  recoverModeTabs(chat, kept);
  state().reopenTab(other, "mode-terminal-d", "/unrelated");
  const view = render(<ModeTerminal floating scope="one" />);
  const b = screen.getByRole("tab", { name: "/work/b" });
  fireEvent.keyDown(b, { key: "ArrowLeft", altKey: true, shiftKey: true });
  expect(order()).toEqual(["mode-terminal-b", "mode-terminal-a", "mode-terminal-c"]);
  expect(state().activeByChat[chat]).toBe("mode-terminal-a");
  expect(screen.getByText("Attached to mode-terminal-a")).toBeTruthy();
  expect(sessionStorage.getItem(chat)).not.toContain("/work/");
  view.unmount();
  useTerminalStore.setState({ tabsByChat: {}, activeByChat: {} });
  recoverModeTabs(chat, kept);
  expect(order()).toEqual(["mode-terminal-b", "mode-terminal-a", "mode-terminal-c"]);
  expect(state().activeByChat[chat]).toBe("mode-terminal-a");
  expect(api.open).not.toHaveBeenCalled();
  expect(api.close).not.toHaveBeenCalled();
});

it("moves a tab from its context menu without selecting the background terminal", async () => {
  recoverModeTabs(chat, kept);
  render(<ModeTerminal floating scope="one" />);
  fireEvent.contextMenu(screen.getByRole("tab", { name: "/work/b" }));
  fireEvent.click(await screen.findByRole("menuitem", { name: /Move tab right/ }));
  expect(order()).toEqual(["mode-terminal-a", "mode-terminal-c", "mode-terminal-b"]);
  expect(state().activeByChat[chat]).toBe("mode-terminal-a");
  expect(api.open).not.toHaveBeenCalled();
  expect(api.close).not.toHaveBeenCalled();
});

it("keeps a scope's implicit selection and rejects a stale tab or index", () => {
  recoverModeTabs(chat, kept);
  useTerminalStore.setState({ activeByChat: {} });
  const before = state();
  reorderModeTab(chat, "mode-terminal-unlisted", 0);
  reorderModeTab(chat, "mode-terminal-a", 3);
  reorderModeTab(chat, "mode-terminal-a", -1);
  reorderModeTab(other, "mode-terminal-a", 1);
  expect(state()).toBe(before);
  reorderModeTab(chat, "mode-terminal-c", 0);
  expect(state().activeByChat[chat]).toBe("mode-terminal-c");
});

it("uses Orca's Mac shortcuts to split, focus and zoom without changing sessions", async () => {
  vi.stubGlobal("navigator", { ...navigator, platform: "MacIntel" });
  recoverModeTabs(chat, [kept[0]!]);
  render(<ModeTerminal floating scope="one" />);
  const press = (key: string, shiftKey = false) => {
    const host = document.querySelector<HTMLElement>(
      "[data-terminal-pane][data-focused] [data-cwd]",
    )!;
    host.classList.add("terminal-host");
    return fireEvent.keyDown(host, { key, shiftKey, metaKey: true });
  };
  const focus = () => state().tabsByChat[chat]![0]!.layout?.focus;
  expect(press("d")).toBe(false);
  await waitFor(() => expect(screen.getAllByText(/Attached to/)).toHaveLength(2));
  const second = focus();
  press("[");
  expect(focus()).toBe("mode-terminal-a");
  press("]");
  expect(focus()).toBe(second);
  press("Enter", true);
  expect(screen.getAllByText(/Attached to/)).toHaveLength(1);
  press("Enter", true);
  expect(screen.getAllByText(/Attached to/)).toHaveLength(2);
  expect(api.open).toHaveBeenCalledOnce();
  expect(api.close).not.toHaveBeenCalled();
});

it("equalizes nested peer columns in the active tab with Ctrl+B =", async () => {
  recoverModeTabs(chat, [kept[0]!]);
  render(<ModeTerminal floating scope="one" />);
  for (const count of [2, 3]) {
    fireEvent.click(screen.getByRole("button", { name: "Split right" }));
    await waitFor(() => expect(screen.getAllByText(/Attached to/)).toHaveLength(count));
  }
  const pane = screen.getAllByText(/Attached to/).at(-1)!;
  fireEvent.keyDown(pane, { key: "b", ctrlKey: true });
  fireEvent.keyDown(pane, { key: "=" });
  expect(state().tabsByChat[chat]![0]!.layout?.root).toMatchObject({
    ratio: expect.closeTo(1 / 3),
    second: { ratio: 0.5 },
  });
  expect(api.open).toHaveBeenCalledTimes(2);
});
