import { beforeEach, expect, it, vi } from "vitest";
import { useTerminalStore } from "./terminal_store";
import {
  activePaneId,
  activatePane,
  cycleTerminal,
  rememberPaneSizes,
  paneSizes,
} from "./terminal_groups";

const state = useTerminalStore.getState;

beforeEach(() => {
  useTerminalStore.setState({ tabsByChat: {}, activeByChat: {} });
});

it("cycles through tabs and panes in order and preserves selection per group", () => {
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

it("persists only complete valid splits and real pane focus in the existing chat record", async () => {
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
  await vi.waitFor(() => {
    const saved = JSON.parse(localStorage.getItem("misty.chatTerminalTabs")!);
    expect(saved.tabsByChat.chat[0]).toMatchObject({ activePaneId: b, paneSizes: [65, 35] });
  });
  state().splitTab("chat", a, "horizontal");
  expect(paneSizes(tab())).toBeUndefined();
  activatePane("chat", a, b);
  expect(activePaneId(tab())).toBe(b);
});
