import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const page = vi.hoisted(() => ({ focused: true, commands: {} as Record<string, unknown> }));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  useWorkspaceViewFocused: () => page.focused,
}));
vi.mock("./views/browser_parts", () => ({ keyCommands: () => page.commands }));
vi.mock("@/shared/platform/desktop_os", async (original) => ({
  ...(await original<object>()),
  desktopOs: () => "macos",
}));
import { commandRegistry } from "@/features/commands";
import { dispatchShortcutEvent, registerShortcutHandler } from "@/features/shortcuts";
import type { TabsStore } from "./store/tabs_store";
import { useFilesCommands } from "./use_files_commands";

const area = document.createElement("div");
const search = document.createElement("input");
const tabs = {
  getState: () => ({
    active: "one",
    sides: [
      {
        id: "one",
        open: "tab",
        tabs: [{ id: "tab", pane: { area: { current: area }, searchRef: { current: search } } }],
      },
    ],
  }),
} as unknown as TabsStore;

const offered = () =>
  commandRegistry
    .getSnapshot()
    .filter((command) => command.id.startsWith("files.") && command.available?.())
    .map((command) => command.shortcutId);

const press = (target: Element) => {
  const event = new KeyboardEvent("keydown", {
    key: "r",
    code: "KeyR",
    metaKey: true,
    bubbles: true,
    cancelable: true,
  });
  Object.defineProperty(event, "target", { value: target });
  return dispatchShortcutEvent(event);
};

beforeEach(() => {
  page.focused = true;
  page.commands = { selected: ["a"], reveal: vi.fn(), up: vi.fn() };
  document.body.append(area, search);
});
afterEach(() => {
  area.remove();
  search.remove();
});

it("offers in Misty's search what Files can do now, and only while it is in use", () => {
  const { rerender, unmount } = renderHook(() => useFilesCommands(tabs));
  expect(offered()).toContain("files.reveal");
  expect(offered()).not.toContain("files.paste");
  page.commands = { ...page.commands, selected: [] };
  expect(offered()).not.toContain("files.reveal");
  page.focused = false;
  rerender();
  expect(offered()).toEqual([]);
  unmount();
  expect(commandRegistry.getSnapshot().some(({ id }) => id.startsWith("files."))).toBe(false);
});

it("runs a command from the search once the search has closed", () => {
  vi.useFakeTimers({ toFake: ["requestAnimationFrame"] });
  try {
    const { unmount } = renderHook(() => useFilesCommands(tabs));
    const up = commandRegistry.getSnapshot().find((each) => each.shortcutId === "files.up");
    act(() => up?.run());
    expect(page.commands.up).not.toHaveBeenCalled();
    act(() => vi.runAllTimers());
    expect(page.commands.up).toHaveBeenCalledOnce();
    unmount();
  } finally {
    vi.useRealTimers();
  }
});

it("keeps its shortcuts from the window only while the keyboard is on the items", () => {
  const refresh = vi.fn(() => true);
  const stop = registerShortcutHandler("navigation.refresh", refresh);
  const { unmount } = renderHook(() => useFilesCommands(tabs));
  expect(press(area)).toBe(false);
  expect(refresh).not.toHaveBeenCalled();
  expect(press(document.body)).toBe(true);
  page.commands = { ...page.commands, selected: [] };
  expect(press(area)).toBe(true);
  unmount();
  expect(press(area)).toBe(true);
  expect(refresh).toHaveBeenCalledTimes(3);
  stop();
});
