import { renderHook, cleanup, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { useNewTerminalTab } from "./use_new_terminal_tab";
import { showFloatingTerminal } from "@/desktop/shell/DesktopLayout/floating_terminal_open";
const host = vi.hoisted(() => ({ open: vi.fn(), run: vi.fn(), side: "alpha" }));
vi.mock("@/features/agents", () => ({ openScratchTerminal: host.open }));
vi.mock("@/features/app-windows", () => ({
  useWorkspaceStore: Object.assign(() => host.side, { getState: () => host }),
}));
vi.mock("@/features/shortcuts", () => ({
  useShortcutHandler: (id: string, run: () => void, enabled: boolean) => {
    if (id === "tab.newTerminal" && enabled) host.run.mockImplementation(run);
  },
}));
vi.mock("@/desktop/shell/DesktopLayout/workbench/worktrees", () => ({ failureText: String }));
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
  host.side = "alpha";
});
it("opens a fresh private tab, coalescing only simultaneous invocations", async () => {
  host.open.mockResolvedValue("mode-terminal-test");
  const shown = vi.fn();
  const off = showFloatingTerminal.listen(shown);
  try {
    renderHook(() => useNewTerminalTab("scope", true));
    host.run();
    host.run();
    await waitFor(() => expect(shown).toHaveBeenCalledExactlyOnceWith("scope"));
    expect(host.open).toHaveBeenCalledExactlyOnceWith("scope", expect.any(Function));
    host.run();
    await waitFor(() => expect(shown).toHaveBeenCalledTimes(2));
  } finally {
    off();
  }
});
it.each(["space", "unmount"])("ignores a late result after %s", async (why) => {
  let finish!: (v: string) => void;
  const pending = new Promise<string>((resolve) => {
    finish = resolve;
  });
  host.open.mockReturnValue(pending);
  const shown = vi.fn();
  const off = showFloatingTerminal.listen(shown);
  try {
    const view = renderHook(() => useNewTerminalTab("scope", true));
    host.run();
    if (why === "space") host.side = "other";
    else view.unmount();
    expect(host.open.mock.calls[0]![1]()).toBe(false);
    finish("stale");
    await pending;
    expect(shown).not.toHaveBeenCalled();
  } finally {
    off();
  }
});
