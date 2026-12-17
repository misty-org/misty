import { useNavigate } from "react-router-dom";
import { EmptyState } from "@misty/ui";
import { useWorkspaceViewFocused } from "@/features/app-windows";
import { SimulatorSection } from "@/features/devices/hub";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { useWorkspaceCatalog } from "./catalog";
import { openSimulatorTab, simulatorWorkspace } from "./simulator_tab";

export function WorkspaceSimulator({
  spaceId,
  route,
  scope,
}: {
  spaceId: string | null;
  route: string;
  scope: string;
}) {
  const navigate = useNavigate();
  const focused = useWorkspaceViewFocused();
  const catalog = useWorkspaceCatalog(scope);
  const entry = simulatorWorkspace(spaceId, route, catalog);
  if (!entry || !hasTauriInternals())
    return <EmptyState title="Simulator unavailable in this workspace" />;
  return (
    <SimulatorSection
      key={entry.id}
      simulator={{
        workspaceName: entry.name,
        active: focused,
        onReturn: () => openSimulatorTab(spaceId, entry.id, navigate, true),
      }}
    />
  );
}
