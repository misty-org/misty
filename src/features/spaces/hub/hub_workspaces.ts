export type TileId =
  | "orchestrator"
  | "projects"
  | "needs_you"
  | "agents"
  | "devices"
  | "recent"
  | "terminal"
  | "connectors"
  | "skills"
  | "memory";

export interface HubPaneItem {
  key: string;
  kind: TileId;
  terminalId?: string;
  folder?: string;
}

export interface HubWorkspace {
  id: string;
  name: string;
  panes: HubPaneItem[];
}

export interface HubWorkspaceState {
  activeId: string;
  workspaces: HubWorkspace[];
}

export const TILE_TITLES: Record<TileId, string> = {
  orchestrator: "Orchestrator",
  projects: "Projects",
  needs_you: "Inbox",
  agents: "Agents",
  devices: "Devices",
  recent: "Recent",
  terminal: "Terminal",
  connectors: "Connectors",
  skills: "Skills",
  memory: "Memory",
};

export const ADDABLE_PANES: TileId[] = [
  "orchestrator",
  "projects",
  "needs_you",
  "agents",
  "devices",
  "recent",
  "terminal",
  "connectors",
  "skills",
  "memory",
];

export const PANE_SHORTCUT_KEYS: Record<TileId, string> = {
  orchestrator: "1",
  projects: "2",
  needs_you: "3",
  agents: "4",
  devices: "5",
  recent: "6",
  terminal: "7",
  connectors: "8",
  skills: "9",
  memory: "0",
};

const VALID_TILES = new Set<TileId>(ADDABLE_PANES);

export function defaultWorkspaceState(): HubWorkspaceState {
  return {
    activeId: "ws-1",
    workspaces: [
      {
        id: "ws-1",
        name: "Workspace 1",
        panes: [
          { key: "p-orchestrator", kind: "orchestrator" },
          { key: "p-projects", kind: "projects" },
          { key: "p-needs_you", kind: "needs_you" },
          { key: "p-agents", kind: "agents" },
          { key: "p-devices", kind: "devices" },
          { key: "p-recent", kind: "recent" },
        ],
      },
    ],
  };
}

function storageKey(spaceId: string): string {
  return `misty.hubWorkspaces.v2.${spaceId}`;
}

export function readWorkspaces(spaceId: string): HubWorkspaceState {
  try {
    const raw = localStorage.getItem(storageKey(spaceId));
    if (!raw) return defaultWorkspaceState();
    const parsed = JSON.parse(raw) as Partial<HubWorkspaceState>;
    if (!Array.isArray(parsed.workspaces) || parsed.workspaces.length === 0) {
      return defaultWorkspaceState();
    }
    const workspaces: HubWorkspace[] = parsed.workspaces
      .map((ws, index) => {
        const panes: HubPaneItem[] = Array.isArray(ws?.panes)
          ? ws.panes.filter(
              (pane): pane is HubPaneItem =>
                Boolean(pane && typeof pane.key === "string" && VALID_TILES.has(pane.kind)),
            )
          : [];
        return {
          id: typeof ws?.id === "string" && ws.id ? ws.id : `ws-${index + 1}`,
          name:
            typeof ws?.name === "string" && ws.name.trim()
              ? ws.name.trim()
              : `Workspace ${index + 1}`,
          panes: panes.length
            ? panes
            : [{ key: `p-terminal-${index}`, kind: "terminal" as const }],
        };
      })
      .filter((ws) => ws.panes.length > 0);
    if (workspaces.length === 0) return defaultWorkspaceState();
    const activeId =
      typeof parsed.activeId === "string" && workspaces.some((ws) => ws.id === parsed.activeId)
        ? parsed.activeId
        : workspaces[0]!.id;
    return { activeId, workspaces };
  } catch {
    return defaultWorkspaceState();
  }
}

export function saveWorkspaces(spaceId: string, state: HubWorkspaceState): void {
  try {
    localStorage.setItem(storageKey(spaceId), JSON.stringify(state));
  } catch {
    return;
  }
}
