import { PanelsTopLeft } from "lucide-react";
import { EmptyState } from "@misty/ui";
import type { Space } from "@/features/spaces";
import { ArchivedWorkspace } from "./ArchivedWorkspace";
import { moveWorkspacesToSpace, requestWorkspace, useWorkspaceCatalog } from "./catalog";
import { sessionKey } from "./workspace_sessions";
import { WorkspaceBody } from "./WorkspaceBody";

export function WorkspaceHome({
  scope,
  id,
  space,
  tabId,
}: {
  scope: string;
  id: string;
  space?: Space;
  tabId?: string;
}) {
  const { items } = useWorkspaceCatalog(scope);
  const entry = items.find((item) => item.id === id);
  if (!entry)
    return (
      <EmptyState
        icon={PanelsTopLeft}
        title="Workspace unavailable on this computer"
        action={{
          label: "Switch workspace",
          onClick: () => requestWorkspace.run(scope, { kind: "switch" }),
        }}
      />
    );
  const archived = entry.archived
    ? {
        line: entry.leftSpace
          ? `This workspace was in ${entry.leftSpace}. You can read it, or bring it into ${space?.name ?? "this Space"}.`
          : "This workspace is archived. You can read it, or bring it back.",
        restore: () => moveWorkspacesToSpace(scope, [id], space?.id ?? null),
      }
    : null;
  return (
    <ArchivedWorkspace value={archived}>
      <WorkspaceBody
        key={sessionKey(scope, id)}
        entry={entry}
        entries={items}
        scope={scope}
        space={space}
        tabId={tabId}
      />
    </ArchivedWorkspace>
  );
}
