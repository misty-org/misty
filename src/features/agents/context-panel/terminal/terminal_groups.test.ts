import { beforeEach, expect, it } from "vitest";
import { modeTerminalKey, useTerminalStore } from "./terminal_store";
import {
  activePaneId,
  activatePane,
  cycleTerminal,
  rememberPaneSizes,
  paneSizes,
} from "./terminal_groups";
import { addSplit, editLayout } from "./mode_sessions";
import { swapPanes } from "./tile_layout";

const state = useTerminalStore.getState;

beforeEach(() => {
  useTerminalStore.setState({ tabsByChat: {}, activeByChat: {}, launchTabs: {} });
});

it("cycles through T3 tabs and panes in order and preserves selection per group", () => {
  const a = state().newTab("chat", "/repo");
  const b = state().splitTab("chat", a, "vertical")!;
  const c = state().newTab("chat", "/repo");
  const foreign = state().newTab("other", "/repo");
  const selected = () => state().activeByChat.chat;
  const focused = () => activePaneId(state().tabsByChat.chat![0]!);
  expect(focused()).toBe(b);
  cycleTerminal("chat", -1);
  expect(selected()).toBe(a);
  expect(focused()).toBe(b);
  cycleTerminal("chat", -1);
  expect(focused()).toBe(a);
  cycleTerminal("chat", -1);
  expect(selected()).toBe(c);
  cycleTerminal("chat", 1);
  expect(selected()).toBe(a);
  cycleTerminal("chat", 1);
  expect(focused()).toBe(b);
  const before = state();
  activatePane("chat", a, foreign);
  activatePane("chat", foreign, foreign);
  cycleTerminal("absent", 1);
  expect(state()).toBe(before);
  expect(state().activeByChat.other).toBe(foreign);
});

it("cycles Shells in current visual order, keeping zoomed focus and other spaces intact", () => {
  const chat = modeTerminalKey("space");
  const other = modeTerminalKey("other");
  state().reopenTab(chat, "a", "/repo");
  addSplit(chat, "a", "a", { id: "b", folder: "/repo" }, "horizontal");
  editLayout(chat, "a", (layout) => ({ ...swapPanes(layout, "a", "b"), zoomed: true }));
  state().reopenTab(chat, "c", "");
  state().reopenTab(other, "private", "");
  cycleTerminal(chat, 1);
  expect(state().activeByChat[chat]).toBe("a");
  expect(state().tabsByChat[chat]![0]!.layout?.focus).toBe("b");
  cycleTerminal(chat, 1);
  expect(state().tabsByChat[chat]![0]!.layout).toMatchObject({ focus: "a", zoomed: true });
  cycleTerminal(chat, 1);
  expect(state().activeByChat[chat]).toBe("c");
  expect(state().activeByChat[other]).toBe("private");
  expect(localStorage.getItem("misty.chatTerminalTabs")).not.toContain("private");
});

it("persists only complete valid splits and real pane focus in the existing chat record", () => {
  const a = state().newTab("chat", "/repo");
  const b = state().splitTab("chat", a, "horizontal")!;
  const tab = () => state().tabsByChat.chat![0]!;
  const before = state();
  for (const sizes of [[20], [0, 100], [-1, 101], [30, 30], [30, NaN], [30, 30, 40]]) {
    rememberPaneSizes("chat", a, sizes);
  }
  expect(before).toBe(state());
  rememberPaneSizes("chat", a, [65, 35]);
  expect(paneSizes(tab())).toEqual([65, 35]);
  const saved = JSON.parse(localStorage.getItem("misty.chatTerminalTabs")!);
  expect(saved.tabsByChat.chat[0]).toMatchObject({ activePaneId: b, paneSizes: [65, 35] });
  state().splitTab("chat", a, "horizontal");
  expect(paneSizes(tab())).toBeUndefined();
  activatePane("chat", a, b);
  expect(activePaneId(tab())).toBe(b);
});
