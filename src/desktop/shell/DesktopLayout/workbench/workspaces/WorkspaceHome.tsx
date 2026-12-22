import { ArchiveRestore, PanelsTopLeft } from "lucide-react";
import { EmptyState } from "@misty/ui";
import type { Space } from "@/features/spaces";
import { parseBotWorkspaceId } from "@/features/sessions";
import { requestWorkspace, updateLocalWorkspace, useWorkspaceCatalog } from "./catalog";
import { sessionKey } from "./workspace_sessions";
import { WorkspaceBody } from "./WorkspaceBody";
import { BotThreadView } from "./BotThreadView";

export function WorkspaceHome({
  scope,
  id,
  space,
  tabId,
  automationSpaceId,
  onEditingChange,
}: {
  scope: string;
  id: string;
  space?: Space;
  tabId?: string;
  automationSpaceId?: string;
  onEditingChange?(editing: boolean): void;
}) {
  const { items } = useWorkspaceCatalog(scope);
  const botId = parseBotWorkspaceId(id);
  if (botId) {
    return <BotThreadView key={`bot:${botId}`} botId={botId} />;
  }
  const entry = items.find((item) => item.id === id);
  if (!entry || entry.archived)
    return (
      <EmptyState
        icon={entry ? ArchiveRestore : PanelsTopLeft}
        title={entry ? "This workspace is archived" : "Workspace unavailable on this computer"}
        action={
          entry
            ? {
                label: "Restore workspace",
                onClick: () => updateLocalWorkspace(scope, id, { archived: false }),
              }
            : {
                label: "Switch workspace",
                onClick: () => requestWorkspace.run(scope, { kind: "switch" }),
              }
        }
      />
    );
  return (
    <WorkspaceBody
      key={sessionKey(scope, id)}
      entry={entry}
      entries={items}
      scope={scope}
      space={space}
      tabId={tabId}
      automationSpaceId={automationSpaceId}
      onEditingAutomation={onEditingChange}
    />
  );
}
