import { type WorkspaceView } from "./workspaceViews";

function createTab(placeholder: boolean): WorkspaceView {
  const now = Date.now();
  const id = `tab:${crypto.randomUUID()}`;
  return {
    id,
    surfaceId: "work",
    groupKey: "app:workbench",
    instanceKey: id,
    title: "Build",
    route: "/build",
    sidebarVisible: true,
    state: {},
    createdAt: now,
    lastFocusedAt: now,
    placeholder,
  };
}
export function createDefaultWorkspaceView(): WorkspaceView {
  return createTab(true);
}
