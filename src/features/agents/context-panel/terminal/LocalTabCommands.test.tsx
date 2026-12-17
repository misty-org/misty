import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { invokeShortcutCommand, dispatchShortcutEvent } from "@/features/shortcuts";
import { api } from "./ModeTerminal.fixture";
import { ModeTerminal } from "./ModeTerminal";
import { modeTerminalKey, useTerminalStore } from "./terminal_store";
import { detectShortcutPlatform } from "@/shared/shortcuts/bindings";
import { getNextTerminalCycleTab } from "@/shared/lib/terminal_tab_cycle";

const chat = modeTerminalKey("one");
const second = modeTerminalKey("elsewhere");
const tab = (id: string) => ({ id, folder: "", title: id });
const active = () => useTerminalStore.getState().activeByChat[chat];
function setup() {
  useTerminalStore.setState({
    tabsByChat: { [chat]: [tab("first"), tab("last")], [second]: [tab("remote")] },
    activeByChat: { [chat]: "first", [second]: "remote" },
  });
  render(<ModeTerminal floating scope="one" />);
}
it("cycles existing local tab IDs and opens the existing tab rename dialog without launching a shell", async () => {
  setup();
  act(() => {
    expect(invokeShortcutCommand("workspace.previous_terminal_tab")).toBe(true);
  });
  expect(active()).toBe("last");
  act(() => {
    expect(invokeShortcutCommand("workspace.next_terminal_tab")).toBe(true);
  });
  expect(active()).toBe("first");
  act(() => {
    expect(invokeShortcutCommand("workspace.rename_tab")).toBe(true);
  });
  const dialog = await screen.findByRole("dialog", { name: "Rename tab" });
  fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "Tests" } });
  await act(async () => {
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  });
  const state = useTerminalStore.getState();
  expect(state.tabsByChat[chat]?.[0].title).toBe("Tests");
  expect(state.tabsByChat[second]).toEqual([tab("remote")]);
  expect(api.open).not.toHaveBeenCalled();
  expect(api.close).not.toHaveBeenCalled();
  expect(api.label).not.toHaveBeenCalled();
});
it("respects xterm, other dialogs and active floating-terminal chrome", () => {
  setup();
  const control = screen.getAllByRole("tab")[0]!;
  const panel = control.closest(".terminal-panel")!.parentElement!;
  panel.setAttribute("role", "dialog");
  const press = () => {
    const event = new KeyboardEvent("keydown", {
      key: "PageDown",
      code: "PageDown",
      ctrlKey: true,
      shiftKey: detectShortcutPlatform() !== "macos",
      cancelable: true,
    });
    Object.defineProperty(event, "target", { value: control });
    return dispatchShortcutEvent(event);
  };
  control.focus();
  expect(press()).toBe(false);
  panel.setAttribute("data-floating-terminal-panel", "");
  control.classList.add("xterm");
  expect(press()).toBe(false);
  control.classList.remove("xterm");
  act(() => {
    expect(press()).toBe(true);
  });
  expect(active()).toBe("last");
  expect(api.open).not.toHaveBeenCalled();
});
it("preserves exact duplicate-session tab identity", () => {
  const a = { id: "entity", tabId: "one", type: "terminal" as const };
  const b = { ...a, tabId: "two" };
  const chat = { id: "entity", tabId: "chat", type: "agent-session" as const };
  expect(getNextTerminalCycleTab([a, b, chat], b, 1)).toEqual(chat);
  expect(getNextTerminalCycleTab([a, b, chat], chat, 1)).toEqual(a);
  expect(getNextTerminalCycleTab([a], a, 1)).toBeUndefined();
});
