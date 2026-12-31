import { reconcileGroupIdentities } from "@/features/app-windows/panes/groupIdentity";
import type { WorkspaceLayout } from "./workspaceViews";
import type { WorkspaceStore } from "./useWorkspaceStore";
import { withActiveWindowLayout } from "@/features/app-windows/profiles/windows";

export function withLayout(state: WorkspaceStore, layout: WorkspaceLayout) {
  return withActiveWindowLayout(reconcileGroupIdentities(layout, state.layout));
}
