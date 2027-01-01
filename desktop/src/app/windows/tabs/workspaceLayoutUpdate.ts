import { reconcileGroupIdentities } from "@app/windows/panes/groupIdentity";
import type { WorkspaceLayout } from "./workspaceViews";
import type { WorkspaceStore } from "./useWorkspaceStore";
import { withActiveWindowLayout } from "@app/windows/profiles/windows";

export function withLayout(state: WorkspaceStore, layout: WorkspaceLayout) {
  return withActiveWindowLayout(reconcileGroupIdentities(layout, state.layout));
}
