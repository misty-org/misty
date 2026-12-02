import { reconcileGroupIdentities } from "@/features/app-windows/panes/group_identity";
import type { WorkspaceLayout } from "./workspace_views";
import type { WorkspaceStore } from "./use_workspace_store";
import { withActiveWindowLayout } from "@/features/app-windows/profiles/windows";

export function withLayout(state: WorkspaceStore, layout: WorkspaceLayout) {
  return withActiveWindowLayout(reconcileGroupIdentities(layout, state.layout));
}
