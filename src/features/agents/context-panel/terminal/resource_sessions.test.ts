import { beforeEach, describe, expect, it, vi } from "vitest";
import { addSplit } from "./mode_sessions";
import { controlResourceSession, readResourceSessions } from "./resource_sessions";
import { modeTerminalKey, useTerminalStore } from "./terminal_store";
import { receiveTerminalState, useTerminalLive } from "./terminal_live";
import { useTerminalSurface } from "./terminal_surface";

const api = vi.hoisted(() => ({ modeTabs: vi.fn(), close: vi.fn() }));
vi.mock("./terminal_api", () => ({ terminalAPI: api, TERMINAL_GONE: "Gone" }));
vi.mock("./sessions", () => ({ clearTerminalSessionState: vi.fn() }));
vi.mock("@/features/agents/engines/engines_api", () => ({
  folderName: (folder: string) => folder.split("/").pop(),
}));

const scope = '["alice","profile","main","space"]';
const chat = modeTerminalKey(scope);
const shell = {
  id: "mode-terminal-one",
  folder: "/src/app",
  title: "dev",
  running: true,
  shown: true,
};
const pane = { ...shell, title: "tests", id: "mode-terminal-two" };
function split() {
  const { reopenTab } = useTerminalStore.getState();
  reopenTab(chat, shell.id, shell.folder);
  addSplit(chat, shell.id, shell.id, pane, "horizontal");
  reopenTab(chat, "mode-terminal-another", shell.folder);
}

beforeEach(() => {
  vi.resetAllMocks();
  sessionStorage.clear();
  useTerminalStore.setState({ tabsByChat: {}, activeByChat: {} });
  useTerminalLive.setState({ byId: {} });
  useTerminalSurface.setState({}, true);
  api.modeTabs.mockResolvedValue([
    shell,
    pane,
    { ...shell, id: "mode-terminal-gone", running: false },
    { ...shell, id: "tui-herdr" },
    { ...shell, id: "agent-tool" },
  ]);
});

describe("resource manager terminals", () => {
  it("never exposes TUI clients, agent tools or closed shells and does not restore layouts on read", async () => {
    const sessions = await readResourceSessions(scope);
    expect(sessions.map((s) => s.id)).toEqual([shell.id, pane.id]);
    expect(sessions[0]?.binding).toBe("pending");
    expect(api.modeTabs).toHaveBeenCalledWith(scope);
    expect(useTerminalStore.getState().tabsByChat[chat]).toBeUndefined();
    await expect(readResourceSessions("")).rejects.toThrow("Choose a workspace");
    expect(api.modeTabs).toHaveBeenCalledTimes(1);
  });
  it("focuses the exact split in the original tab and keeps other shells", async () => {
    split();
    receiveTerminalState({
      id: shell.id,
      state: "working",
      title: null,
      customLabel: "Build",
      agent: "claude",
    });
    const [target] = await readResourceSessions(scope);
    expect(target).toMatchObject({
      label: "Build",
      state: "working",
      agent: "claude",
      binding: "bound",
    });
    await controlResourceSession(scope, target!, "reveal", () => true);
    const store = useTerminalStore.getState();
    expect(store.activeByChat[chat]).toBe(shell.id);
    expect(store.tabsByChat[chat]?.[0]?.layout?.focus).toBe(shell.id);
    expect(store.tabsByChat[chat]).toHaveLength(2);
    expect(useTerminalSurface.getState()[scope]?.view).toBe("shells");
    expect(api.close).not.toHaveBeenCalled();
  });
  it("restores an unbound shell on a direct jump without spawning a replacement", async () => {
    useTerminalStore.getState().reopenTab(chat, shell.id, shell.folder);
    const [, target] = await readResourceSessions(scope);
    expect(target?.binding).toBe("unbound");
    await controlResourceSession(scope, target!, "reveal", () => true);
    expect(useTerminalStore.getState().activeByChat[chat]).toBe(pane.id);
  });
  it("checks native membership and current ownership again before acting", async () => {
    const [target] = await readResourceSessions(scope);
    await controlResourceSession(scope, target!, "reveal", () => false);
    await controlResourceSession(scope, target!, "end", () => false);
    expect(useTerminalStore.getState().tabsByChat[chat]).toBeUndefined();
    api.modeTabs.mockResolvedValue([{ ...shell, folder: "/other" }]);
    await expect(controlResourceSession(scope, target!, "end", () => true)).rejects.toThrow(
      "no longer available",
    );
    api.modeTabs.mockResolvedValue([shell]);
    receiveTerminalState({ id: shell.id, state: "working", agent: "claude", title: "dev" });
    await expect(controlResourceSession(scope, target!, "end", () => true)).rejects.toThrow(
      "changed",
    );
    expect(api.close).not.toHaveBeenCalled();
  });
  it("ends only the reviewed pane and leaves siblings and other tabs open", async () => {
    split();
    const [, target] = await readResourceSessions(scope);
    await controlResourceSession(scope, target!, "end", () => true);
    expect(api.close.mock.calls).toEqual([[pane.id]]);
    const tabs = useTerminalStore.getState().tabsByChat[chat];
    expect(tabs).toHaveLength(2);
    expect(tabs?.[0]?.layout?.focus).toBe(shell.id);
    expect(tabs?.[0]?.panes?.map((p) => p.id)).toEqual([shell.id]);
  });
});
