import { useContext, useState, type ReactNode } from "react";
import { vi } from "vitest";
import { WorkspaceToolsContext } from "@/features/agents/context-panel/workspace_tools";
import type { Space } from "@/features/spaces";

/** What the workspace flow tests answer for the native host and the features around a workspace. */
export const host = {
  account: "",
  invoke: vi.fn(),
  selectFolder: vi.fn(),
  status: vi.fn(),
  open: vi.fn(),
  pick: vi.fn(),
  linked: vi.fn(),
  extras: vi.fn(),
  list: vi.fn(),
  control: vi.fn(),
  write: vi.fn(),
  openPane: vi.fn(),
  shortcuts: new Map<string, () => unknown>(),
  engines: [] as Array<{ id: string; name: string; installed: boolean; version?: string | null }>,
};

// Exercise the workspace tools provided to the frame without mounting native views.
function ToolkitProbe() {
  const tools = useContext(WorkspaceToolsContext);
  const [changes, setChanges] = useState(false);
  return (
    <>
      <button onClick={() => setChanges(true)}>Show changes</button>
      {tools.terminal?.again && <button onClick={tools.terminal.again}>Another terminal</button>}
      {tools.simulator && <div data-testid="simulator-tool" />}
      {tools.files && <div data-testid="files-tool" />}
      {changes && tools.changes?.render()}
    </>
  );
}

export const agentsMock = () => ({
  WorkspaceToolsContext,
  modeTerminalFolder: () => undefined,
  useAgentAccountId: () => host.account,
  useEnginesList: () => ({ data: host.engines, loading: false, error: null }),
  listTerminalAgents: host.extras,
  openWorkspaceAgent: host.linked,
  openScratchTerminal: host.open,
  openTerminalFolder: host.pick,
  openLinkedTerminal: host.linked,
  terminalAPI: { write: host.write },
  useTerminalChat: () => ({ actions: { showingChat: false }, view: null }),
  TerminalView: ({ id, cwd, projection }: { id: string; cwd: string; projection?: ReactNode }) => (
    <div data-testid="terminal-view">
      {id}:{cwd}
      {projection}
    </div>
  ),
  useTerminalLive: () => ({}),
  TERMINAL_CLOSED_EVENT: "closed",
  controlResourceSession: host.control,
  readResourceSessions: host.list,
  useSidePanel: Object.assign(
    (selector: (s: { panes: string[]; activity: boolean }) => unknown) =>
      selector({ panes: [], activity: false }),
    {
      getState: () => ({
        open: host.openPane,
        toggle: vi.fn(),
        toggleActivity: vi.fn(),
        togglePanel: vi.fn(),
      }),
    },
  ),
  sidePanelShown: () => false,
  sidePanelWidened: () => false,
  chatToolInfo: {
    activity: { name: "Overview", icon: () => null, command: "" },
    changes: { name: "Changes", icon: () => null, command: "" },
    files: { name: "Files", icon: () => null, command: "" },
    terminal: { name: "Terminal", icon: () => null, command: "" },
    browser: { name: "Browser", icon: () => null, command: "" },
    ports: { name: "Ports & Terminals", icon: () => null, command: "" },
    tasks: { name: "Background tasks", icon: () => null, command: "" },
    plugins: { name: "Plugin Panels", icon: () => null, command: "" },
  },
  AgentAvatar: () => null,
  AgentWorkspaceFrame: ({
    header,
    children,
    overview,
  }: {
    header?: ReactNode;
    children: ReactNode;
    overview?: ReactNode;
  }) => (
    <div>
      {header}
      {children}
      <aside>{overview}</aside>
      <ToolkitProbe />
    </div>
  ),
  DraftDictation: () => null,
  MistyComposer: ({
    value,
    onChange,
    onSubmit,
    placeholder,
    validationMessage,
    sendBlocked,
  }: {
    value: string;
    onChange(v: string): void;
    onSubmit(): void;
    placeholder?: string;
    validationMessage?: string;
    sendBlocked?: boolean;
  }) => (
    <div>
      <textarea
        aria-label="Workspace prompt"
        placeholder={placeholder}
        value={value}
        onChange={(e) => onChange(e.target.value)}
      />
      <button type="button" disabled={sendBlocked} onClick={onSubmit}>
        Send prompt
      </button>
      {validationMessage ? <div role="alert">{validationMessage}</div> : null}
    </div>
  ),
});

export const spacesMock = (openSpace: () => string | null | undefined) => ({
  ProjectDiffsView: ({ checkout }: { checkout: string }) => <div>Reviewing {checkout}</div>,
  useSpacesStore: (select: (state: { spaces: Space[] }) => unknown) => select({ spaces: [] }),
  useWindowSpace: () => {
    const id = openSpace();
    return id ? { id } : undefined;
  },
  useProjectListResource: () => ({
    data: [
      { id: "secret-project", space_id: "foreign", name: "Confidential" },
      { id: "archived", space_id: "alpha", name: "Old", archived_at: "yesterday" },
      { id: "valid", space_id: "alpha", name: "Website" },
    ],
  }),
  useProjectRepositoryStore: (select: (state: unknown) => unknown) =>
    select({ byProjectId: { "secret-project": "/secret", valid: "/project" } }),
});

export const shortcutsMock = () => ({
  useShortcutHandler: (id: string, handle: () => unknown, enabled: boolean) =>
    enabled ? host.shortcuts.set(id, handle) : host.shortcuts.delete(id),
  useShortcutLabel: () => undefined,
});
