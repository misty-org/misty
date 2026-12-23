import { ArchiveRestore, CodeXml } from "lucide-react";
import { EmptyState } from "@misty/ui";
import type { Space } from "@/features/spaces";
import {
  requestWorkspace,
  updateLocalWorkspace,
  useWorkspaceCatalog,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/catalog";
import { sessionKey } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_sessions";
import { EditorBody } from "./EditorBody";

/**
 * Editor page: shares the exact same workspaces, chats, terminals, and unsaved file edits as Work,
 * arranged in a per-workspace four-area dock around a single or split code surface.
 */
export function EditorPage({
  scope,
  id,
  space,
  tabId,
}: {
  scope: string;
  id?: string;
  space?: Space;
  tabId?: string;
}) {
  const { items } = useWorkspaceCatalog(scope);
  const activeItems = items.filter((item) => !item.archived);
  const resolved = id
    ? items.find((item) => item.id === id)
    : [...activeItems].sort(
        (a, b) => (b.visitedAt ?? b.lastActivityAt ?? 0) - (a.visitedAt ?? a.lastActivityAt ?? 0),
      )[0];

  if (!resolved) {
    return (
      <EmptyState
        icon={CodeXml}
        title="Choose a workspace to edit"
        line="Editor opens the same workspaces as Work, keeping your files, chats, and terminals in sync."
        action={{
          label: activeItems.length ? "Switch workspace" : "Create workspace",
          onClick: () =>
            requestWorkspace.run(scope, { kind: activeItems.length ? "switch" : "new" }),
        }}
      />
    );
  }

  if (resolved.archived) {
    return (
      <EmptyState
        icon={ArchiveRestore}
        title="This workspace is archived"
        action={{
          label: "Restore workspace",
          onClick: () => updateLocalWorkspace(scope, resolved.id, { archived: false }),
        }}
      />
    );
  }

  return (
    <EditorBody
      key={sessionKey(scope, resolved.id)}
      entry={resolved}
      entries={items}
      scope={scope}
      space={space}
      tabId={tabId}
    />
  );
}
