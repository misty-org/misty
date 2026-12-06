import { getCurrentWindow } from "@tauri-apps/api/window";
import { useWorkspaceStore, workspaceSurfaceFromRoute } from "@/features/app-windows";
import { hasTauriInternals } from "@/shared/platform/tauri";

function openInWindow(route: string) {
  const surface = workspaceSurfaceFromRoute(route);
  if (!surface) return;
  if (hasTauriInternals()) {
    const window = getCurrentWindow();
    void window
      .show()
      .then(() => window.setFocus())
      .catch(() => undefined);
  }
  const workspace = useWorkspaceStore.getState();
  const view = workspace.openDestination(surface);
  if (view.route !== route) workspace.updateViewRoute(view.id, route, true);
}

export function openAgentThread(agentId: string, conversationId?: string) {
  const params = new URLSearchParams({ agent: agentId });
  if (conversationId) params.set("conversation", conversationId);
  openInWindow(`/agents?${params}`);
}
