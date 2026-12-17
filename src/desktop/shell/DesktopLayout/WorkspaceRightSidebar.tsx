import { useEffect } from "react";
import {
  Activity,
  Archive,
  CheckSquare,
  Files,
  GitBranch,
  Network,
  Plug,
  ShieldCheck,
} from "lucide-react";
import { RightSidebar, type RightSidebarPanel } from "@misty/ui";
import { activeLayoutView, useWorkspaceStore } from "@/features/app-windows";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import {
  requestWorkspace,
  workspaceRouteId,
} from "./workbench/workspaces/catalog";
import {
  RightSidebarActivityPanel,
  RightSidebarAiVaultPanel,
  RightSidebarChecksPanel,
  RightSidebarFilesPanel,
  RightSidebarPluginsPanel,
  RightSidebarPortsPanel,
  RightSidebarSourceControlPanel,
  RightSidebarTasksPanel,
} from "./WorkspaceRightSidebarPanels";

export type RightSidebarPanelId =
  | "files"
  | "source-control"
  | "checks"
  | "ports"
  | "tasks"
  | "activity"
  | "ai-vault"
  | "plugins";

export const RIGHT_SIDEBAR_PANELS: readonly (RightSidebarPanel & { id: RightSidebarPanelId })[] = [
  { id: "files", label: "Files", icon: Files },
  { id: "source-control", label: "Source Control", icon: GitBranch },
  { id: "checks", label: "Checks", icon: ShieldCheck },
  { id: "ports", label: "Ports", icon: Network },
  { id: "tasks", label: "Tasks & Subagents", icon: CheckSquare },
  { id: "activity", label: "Activity & Context", icon: Activity },
  { id: "ai-vault", label: "AI Vault", icon: Archive },
  { id: "plugins", label: "Plugin Panels", icon: Plug },
];

const validPanelIds = new Set<string>(RIGHT_SIDEBAR_PANELS.map((panel) => panel.id));

export interface RightSidebarState {
  open: boolean;
  width: number;
  activePanel: RightSidebarPanelId;
}

const defaultState: RightSidebarState = {
  open: false,
  width: 320,
  activePanel: "files",
};

function normalizeState(raw: unknown): RightSidebarState | undefined {
  if (!raw || typeof raw !== "object") return undefined;
  const data = raw as Partial<RightSidebarState>;
  return {
    open: data.open === true,
    width:
      typeof data.width === "number" && Number.isFinite(data.width)
        ? Math.max(240, Math.min(560, Math.round(data.width)))
        : defaultState.width,
    activePanel:
      typeof data.activePanel === "string" && validPanelIds.has(data.activePanel)
        ? (data.activePanel as RightSidebarPanelId)
        : defaultState.activePanel,
  };
}

const storage = createDeviceSettingMap<RightSidebarState>({
  scope: "shell.right-sidebar.v1",
  normalize: normalizeState,
});

export function useRightSidebarState(scope: string): RightSidebarState {
  return storage.useEntry(scope) ?? defaultState;
}

export function setRightSidebarState(
  scope: string,
  updater: (prev: RightSidebarState) => RightSidebarState,
): void {
  storage.set(scope, (prev) => updater(prev ?? defaultState));
}

export function openRightSidebar(scope: string, panel?: RightSidebarPanelId): void {
  setRightSidebarState(scope, (prev) => ({
    ...prev,
    open: true,
    activePanel: panel ?? prev.activePanel,
  }));
}

export function toggleRightSidebar(scope: string, panel?: RightSidebarPanelId): void {
  setRightSidebarState(scope, (prev) => {
    if (panel && (!prev.open || prev.activePanel !== panel)) {
      return { ...prev, open: true, activePanel: panel };
    }
    return { ...prev, open: !prev.open };
  });
}

export function WorkspaceRightSidebar({
  scope,
  className,
}: {
  scope: string;
  className?: string;
}) {
  const state = useRightSidebarState(scope);
  const activeRoute = useWorkspaceStore((s) => activeLayoutView(s.layout)?.route);
  const activeWorkspaceId = workspaceRouteId(activeRoute);

  useEffect(
    () =>
      requestWorkspace.listen((owner, intent) => {
        if (owner === scope && intent.kind === "inspector") {
          openRightSidebar(scope, "ports");
        }
      }),
    [scope],
  );

  const active =
    RIGHT_SIDEBAR_PANELS.find((panel) => panel.id === state.activePanel) ??
    RIGHT_SIDEBAR_PANELS[0]!;

  const close = () => setRightSidebarState(scope, (prev) => ({ ...prev, open: false }));

  return (
    <RightSidebar
      open={state.open}
      width={state.width}
      panels={RIGHT_SIDEBAR_PANELS}
      activePanelId={active.id}
      className={className}
      onSelectPanel={(id) =>
        setRightSidebarState(scope, (prev) => ({
          ...prev,
          activePanel: id as RightSidebarPanelId,
        }))
      }
      onOpenChange={(open) => setRightSidebarState(scope, (prev) => ({ ...prev, open }))}
      onWidthChange={(width) => setRightSidebarState(scope, (prev) => ({ ...prev, width }))}
    >
      {active.id === "files" && (
        <RightSidebarFilesPanel scope={scope} activeWorkspaceId={activeWorkspaceId} />
      )}
      {active.id === "source-control" && (
        <RightSidebarSourceControlPanel scope={scope} activeWorkspaceId={activeWorkspaceId} />
      )}
      {active.id === "checks" && (
        <RightSidebarChecksPanel scope={scope} activeWorkspaceId={activeWorkspaceId} />
      )}
      {active.id === "ports" && (
        <RightSidebarPortsPanel
          scope={scope}
          activeWorkspaceId={activeWorkspaceId}
          onClose={close}
        />
      )}
      {active.id === "tasks" && <RightSidebarTasksPanel scope={scope} />}
      {active.id === "activity" && <RightSidebarActivityPanel scope={scope} />}
      {active.id === "ai-vault" && <RightSidebarAiVaultPanel scope={scope} />}
      {active.id === "plugins" && <RightSidebarPluginsPanel />}
    </RightSidebar>
  );
}
