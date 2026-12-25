import type { WorkspaceView } from "@/features/app-windows";
import { openWorkPage } from "@/desktop/shell/DesktopLayout/space_navigation";
import { remoteBotPath } from "./bot_registry";
import { workspacePath } from "./workspaces/catalog";
import { showWorkspaceSession, useWorkspaceSession } from "./workspaces/workspace_session_view";
import {
  AgentRowButton,
  WorkspaceAgentGroups as Groups,
  type AgentRow,
} from "@/features/work/WorkspaceAgentGroups";
import { parseBotWorkspaceId } from "@misty/work/bots/bot_identity";
export { groupWorkspaceAgents } from "@/features/work/WorkspaceAgentGroups";
export { parseBotWorkspaceId };

type Navigation = { activeId?: string; scope: string; onOpen(view: WorkspaceView): void };

function DesktopAgentRow({ row, scope, onOpen, activeId }: Navigation & { row: AgentRow }) {
  const { session, workspaceId, isBot } = row;
  const selected = useWorkspaceSession(scope, workspaceId);
  const title = session.label || session.agent || (isBot ? "Bot" : "Agent");
  return (
    <AgentRowButton
      row={row}
      current={
        isBot
          ? workspaceId === activeId
          : workspaceId === activeId && selected?.target === session.id
      }
      onOpen={() => {
        if (isBot) {
          const id = parseBotWorkspaceId(workspaceId) ?? workspaceId;
          openWorkPage(remoteBotPath(id), onOpen);
          return;
        }
        showWorkspaceSession(scope, workspaceId, {
          kind: "agent",
          target: session.id,
          title,
          provider: session.agent || undefined,
          mode: "chat",
        });
        openWorkPage(workspacePath(null, workspaceId), onOpen);
      }}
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
