import type { ActionBarItem, ResourceSession } from "@misty/ui";
import { Grid2x2Plus, Grid2x2X } from "lucide-react";
import {
  MOST_DOCK_PANELS,
  closeDockPanel,
  dockPanel,
  type useWorkspaceDock,
} from "./workspace_dock";
import type { WorkspaceSession } from "./workspace_session_view";

/** An agent's chat as the session a panel shows. */
export const chatOf = (item: ResourceSession): WorkspaceSession => ({
  kind: "agent",
  title: item.label || item.agent || "Agent",
  provider: item.agent || undefined,
  target: item.id,
  mode: "chat",
});

/**
 * What the bar offers for the split itself. It is the focused quadrant's bar, so both act on that
 * quadrant. A page with no chat open has nothing to split.
 */
export function chatSplitActions(
  scope: string,
  workspaceId: string,
  layout: ReturnType<typeof useWorkspaceDock>,
  index: number,
  splits: boolean,
): ActionBarItem[] {
  const actions: ActionBarItem[] = [];
  if (splits && layout.panels.length < MOST_DOCK_PANELS)
    actions.push({
      id: "split-chat-area",
      icon: Grid2x2Plus,
      label: "Split chat area",
      priority: 2,
      onSelect: () => void dockPanel(scope, workspaceId),
    });
  if (layout.panels.length > 1)
    actions.push({
      id: "close-split",
      icon: Grid2x2X,
      label: "Close this split",
      priority: 2,
      onSelect: () => closeDockPanel(scope, workspaceId, index),
    });
  return actions;
}
