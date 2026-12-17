import { cleanup } from "@testing-library/react";
import type { Terminal } from "@xterm/xterm";
import type { TerminalView as TerminalViewer } from "./TerminalView";
import { afterEach, beforeEach, vi } from "vitest";
import { useTerminalSurface } from "./terminal_surface";
import { useTerminalStore } from "./terminal_store";
import { useTerminalLive, useTerminalPresentation } from "./terminal_live";

export const unlinked = "That path isn't in a linked folder.";
const api = vi.hoisted(() => ({
  pick: vi.fn(),
  invoke: vi.fn(),
  open: vi.fn(),
  label: vi.fn(),
  modeTabs: vi.fn(),
  chat: vi.fn(),
  close: vi.fn(),
  confirm: vi.fn(),
  desktop: vi.fn(),
  signedIn: vi.fn(),
  space: vi.fn(),
  notify: vi.fn(),
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<Record<string, unknown>>()),
  notify: api.notify,
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: api.desktop }));
vi.mock("@/shared/lib/confirm_action", () => ({ confirmAction: api.confirm }));
vi.mock("@/shared/lib/file_pick", () => ({ pickPaths: api.pick }));
vi.mock("@/native/invoke", () => ({ invoke: api.invoke }));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => "account",
  isSignedIn: api.signedIn,
}));
vi.mock("@/features/agents/engines/engines_api", () => ({
  currentSpaceKey: api.space,
  folderName: (folder: string) => folder.split("/").pop(),
}));
vi.mock("./terminal_api", () => ({
  TERMINAL_GONE: "That terminal has closed.",
  terminalAPI: {
    open: api.open,
    close: api.close,
    modeTabs: api.modeTabs,
    label: api.label,
    chat: api.chat,
  },
}));
// This fixture replaces the terminal view. Supply its synthetic dimensions
// explicitly, leaving real measurement to the rendering and browser tests.
vi.mock("./herdr_launch_grid", async (original) => ({
  ...(await original<Record<string, unknown>>()),
  initialHerdrGrid: async () => ({ cols: 100, rows: 30 }),
}));
vi.mock("./TerminalView", async () => {
  const { useRef } = await import("react");
  const { useShellShortcuts } = await import("./shell_shortcuts");
  return {
    TerminalView: function TerminalView({
      id,
      cwd,
      attachOnly,
      copyMode,
      projection,
      paneActions,
      onCloseTab,
      connectPeer,
    }: React.ComponentProps<typeof TerminalViewer>) {
      const host = useRef<HTMLDivElement>(null);
      const term = useRef({} as Terminal);
      useShellShortcuts(
        host,
        term,
        !!attachOnly && !connectPeer && !id.startsWith("tui-") && !copyMode,
        {
          projected: !!projection,
          paneActions,
          close: onCloseTab,
        },
      );
      return (
        <div>
          <div
            ref={host}
            data-terminal-copy={copyMode || undefined}
            data-cwd={cwd}
            hidden={!!projection}
          >
            {projection ? null : attachOnly ? `Attached to ${id}` : "Launching shell"}
          </div>
          {projection}
        </div>
      );
    },
  };
});

beforeEach(() => {
  vi.resetAllMocks();
  sessionStorage.clear();
  useTerminalSurface.setState({}, true);
  useTerminalLive.setState({ byId: {} });
  useTerminalPresentation.setState({}, true);
  api.pick.mockResolvedValue(["/work/repo"]);
  api.desktop.mockReturnValue(true);
  api.space.mockReturnValue("");
  api.open.mockResolvedValue(undefined);
  api.modeTabs.mockResolvedValue([]);
  api.chat.mockResolvedValue(null);
  api.close.mockResolvedValue(undefined);
  useTerminalStore.setState({ tabsByChat: {}, activeByChat: {}, launchTabs: {} });
});
afterEach(cleanup);

export { api };
