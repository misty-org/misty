import type { WorkspaceView } from "@/features/app-windows";
import { openListedChat, openListedTerminal } from "./open_listed_agent";
import type { WorkspaceCardInfo } from "./workspaces/workspace_cards";
import { useWorkspaceSession } from "./workspaces/workspace_session_view";
import {
  AgentRowButton,
  WorkspaceAgentGroups as Groups,
  type AgentRow,
} from "@/features/work/WorkspaceAgentGroups";
export { groupWorkspaceAgents } from "@/features/work/WorkspaceAgentGroups";

type Navigation = {
  activeId?: string;
  scope: string;
  cards: ReadonlyMap<string, WorkspaceCardInfo>;
  onOpen(view: WorkspaceView): void;
};

function DesktopAgentRow({ row, scope, cards, onOpen, activeId }: Navigation & { row: AgentRow }) {
  const { session, workspaceId } = row;
  const selected = useWorkspaceSession(scope, workspaceId);
  const title = session.label || session.agent || "Agent";
  const place = { scope, workspaceId, onOpen };
  return (
    <AgentRowButton
      row={row}
      current={workspaceId === activeId && selected?.target === session.id}
      onOpen={() =>
        row.inTerminal
          ? void openListedTerminal(session, cards.get(workspaceId), place)
          : openListedChat(
              { target: session.id, title, provider: session.agent || undefined },
              place,
            )
      }
    />
  );
}

export function WorkspaceAgentGroups({
  groups,
  ...navigation
}: Navigation & { groups: Record<string, AgentRow[]> }) {
  return (
    <Groups groups={groups} renderRow={(row) => <DesktopAgentRow row={row} {...navigation} />} />
  );
}
