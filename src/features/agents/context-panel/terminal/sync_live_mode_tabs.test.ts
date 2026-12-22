import { beforeEach, describe, expect, it } from "vitest";
import { addSplit, isSharedHostTerminalId, syncLiveModeTabs } from "./mode_sessions";
import { useTerminalStore } from "./terminal_store";
import type { KeptTerminal } from "./terminal_api";

const CHAT = "mode-terminal:test-scope";

function kept(
  id: string,
  folder = "/repo",
  running = true,
  title: string | null = null,
): KeptTerminal {
  return { id, folder, title, running, shown: true };
}

describe("isSharedHostTerminalId", () => {
  it("accepts shared host PTY prefixes and rejects standalone tui and legacy clients", () => {
    expect(isSharedHostTerminalId("mode-terminal-agent-1")).toBe(true);
    expect(isSharedHostTerminalId("workspace-123")).toBe(true);
    expect(isSharedHostTerminalId("terminal-chat")).toBe(false);
    expect(isSharedHostTerminalId("tui-12345678-1234-4123-8123-123456789abc")).toBe(false);
    expect(isSharedHostTerminalId("other-id")).toBe(false);
  });
});

describe("syncLiveModeTabs", () => {
  beforeEach(() => {
    sessionStorage.clear();
    useTerminalStore.setState({ tabsByChat: {}, activeByChat: {} });
  });

  it("recovers initial live tabs when store is empty", () => {
    syncLiveModeTabs(CHAT, [
      kept("mode-terminal-agent-1", "/repo-a", true, "Agent 1"),
      kept("tui-1234", "/repo-a", true),
      kept("mode-terminal-dead", "/repo-a", false),
    ]);
    const tabs = useTerminalStore.getState().tabsByChat[CHAT];
    expect(tabs?.map((t) => t.id)).toEqual(["mode-terminal-agent-1"]);
    expect(useTerminalStore.getState().activeByChat[CHAT]).toBe("mode-terminal-agent-1");
  });

  it("merges newly started GUI PTYs without losing existing split layouts or duplicating panes", () => {
    syncLiveModeTabs(CHAT, [kept("mode-terminal-1", "/repo-a")]);
    addSplit(
      CHAT,
      "mode-terminal-1",
      "mode-terminal-1",
      { id: "mode-terminal-2", folder: "/repo-a" },
      "horizontal",
    );

    syncLiveModeTabs(CHAT, [
      kept("mode-terminal-1", "/repo-a"),
      kept("mode-terminal-2", "/repo-a"),
      kept("workspace-99", "/repo-b", true, "Workspace shell"),
    ]);

    const tabs = useTerminalStore.getState().tabsByChat[CHAT] ?? [];
    expect(tabs).toHaveLength(2);
    expect(tabs[0]?.panes?.map((p) => p.id)).toEqual(["mode-terminal-1", "mode-terminal-2"]);
    expect(tabs[0]?.layout?.root).toMatchObject({ direction: "horizontal" });
    expect(tabs[1]).toMatchObject({
      id: "workspace-99",
      folder: "/repo-b",
      title: "Workspace shell",
    });
  });

  it("prunes exited panes from split layouts and drops fully exited tabs", () => {
    syncLiveModeTabs(CHAT, [kept("mode-terminal-1", "/repo-a"), kept("workspace-2", "/repo-b")]);
    addSplit(
      CHAT,
      "mode-terminal-1",
      "mode-terminal-1",
      { id: "mode-terminal-split", folder: "/repo-a" },
      "vertical",
    );
    useTerminalStore.setState((s) => ({
      activeByChat: { ...s.activeByChat, [CHAT]: "workspace-2" },
    }));

    syncLiveModeTabs(CHAT, [kept("mode-terminal-split", "/repo-a")]);

    const tabs = useTerminalStore.getState().tabsByChat[CHAT] ?? [];
    expect(tabs).toHaveLength(1);
    expect(tabs[0]?.id).toBe("mode-terminal-split");
    expect(tabs[0]?.panes).toBeUndefined();
    expect(useTerminalStore.getState().activeByChat[CHAT]).toBe("mode-terminal-split");
  });
});
