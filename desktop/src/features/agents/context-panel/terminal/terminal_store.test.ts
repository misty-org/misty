import { beforeEach, describe, expect, it, vi } from "vitest";

const close = vi.hoisted(() => vi.fn(async () => {}));
vi.mock("./terminal_api", () => ({ terminalAPI: { close } }));

import { terminalsInTabs, terminalTabTitle, useTerminalStore } from "./terminal_store";

const FOLDER = "/work/app";
const CHAT = "chat-1";

describe("terminal tabs", () => {
  beforeEach(() => {
    close.mockClear();
    useTerminalStore.setState({ tabsByChat: {}, activeByChat: {} });
  });

  it("keeps each chat's tabs apart, even in one folder, and selects a new tab", () => {
    const store = useTerminalStore.getState();
    const first = store.newTab(CHAT, FOLDER);
    const other = store.newTab("chat-2", FOLDER);
    const second = store.newTab(CHAT, "/work/other");
    const state = useTerminalStore.getState();
    expect(state.tabsByChat[CHAT].map((tab) => [tab.id, tab.folder])).toEqual([
      [first, FOLDER],
      [second, "/work/other"],
    ]);
    expect(state.activeByChat[CHAT]).toBe(second);
    expect(state.activeByChat["chat-2"]).toBe(other);
  });

  it("ends a closed tab's shell and selects the tab that took its place", () => {
    const store = useTerminalStore.getState();
    const a = store.newTab(CHAT, FOLDER);
    const b = store.newTab(CHAT, FOLDER);
    const c = store.newTab(CHAT, FOLDER);
    store.selectTab(CHAT, b);
    store.closeTab(CHAT, b);
    expect(close).toHaveBeenCalledWith(b);
    expect(useTerminalStore.getState().activeByChat[CHAT]).toBe(c);
    store.closeTab(CHAT, c);
    expect(useTerminalStore.getState().activeByChat[CHAT]).toBe(a);
  });

  it("keeps the surviving shell when closing a split's original pane", () => {
    const store = useTerminalStore.getState();
    const first = store.newTab(CHAT, FOLDER);
    const second = store.splitTab(CHAT, first, "horizontal");
    expect(terminalsInTabs(useTerminalStore.getState().tabsByChat)).toEqual(
      new Set([first, second]),
    );
    store.closePane(CHAT, first, first);
    expect(close).toHaveBeenCalledExactlyOnceWith(first);
    expect(terminalsInTabs(useTerminalStore.getState().tabsByChat)).toEqual(new Set([second]));
    store.reopenTab("another-chat", second!, FOLDER);
    expect(useTerminalStore.getState().tabsByChat["another-chat"]).toBeUndefined();
    store.closeTab("another-chat", second!);
    expect(close).toHaveBeenCalledTimes(1);
    store.closeTab(CHAT, first);
    expect(close).toHaveBeenLastCalledWith(second);
  });

  it("names tabs by their own title or their place", () => {
    expect(terminalTabTitle({}, 1)).toBe("Terminal 2");
    expect(terminalTabTitle({ title: "Server" }, 1)).toBe("Server");
    expect(terminalTabTitle({}, 1, "vim notes.md")).toBe("vim notes.md");
    expect(terminalTabTitle({ title: "Server" }, 1, "vim notes.md")).toBe("Server");
    const store = useTerminalStore.getState();
    const id = store.newTab(CHAT, FOLDER);
    store.renameTab(CHAT, id, "  ");
    expect(useTerminalStore.getState().tabsByChat[CHAT][0].title).toBeUndefined();
  });

  it("reopens a terminal no tab shows, once", () => {
    const store = useTerminalStore.getState();
    const shown = store.newTab(CHAT, FOLDER);
    store.reopenTab(CHAT, "terminal-kept", "/elsewhere");
    store.reopenTab(CHAT, "terminal-kept", "/elsewhere");
    store.reopenTab("other-chat", shown, FOLDER);
    const state = useTerminalStore.getState();
    expect(state.tabsByChat[CHAT].map((tab) => tab.id)).toEqual([shown, "terminal-kept"]);
    expect(state.tabsByChat[CHAT][1].folder).toBe("/elsewhere");
    expect(state.activeByChat[CHAT]).toBe("terminal-kept");
    expect(state.tabsByChat["other-chat"]).toBeUndefined();
    expect(terminalsInTabs(state.tabsByChat)).toEqual(new Set([shown, "terminal-kept"]));
  });
});
