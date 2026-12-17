import { MenuItem, MenuRadioGroup, MenuRadioItem, MenuSubmenu } from "@misty/ui";
import { currentWorkspace, updateLocalWorkspace, type LocalWorkspaceEntry } from "./catalog";
import { canArchiveWorkspace } from "./files/workspace_drafts";
import { sessionIds, sessionKey } from "./workspace_sessions";
import type { WorkspaceTree } from "./workspace_lineage";

export function WorkspaceOrganization({
  scope,
  tree,
  row,
  active,
}: {
  scope: string;
  tree: WorkspaceTree;
  row: LocalWorkspaceEntry;
  active?: string;
}) {
  const { id } = row;
  const choices = [...tree.byId.values()].filter((item) => tree.canParent(id, item.id));
  const canSleep = () =>
    id !== active && !sessionIds(sessionKey(scope, id)).length && canArchiveWorkspace(scope, id);
  return (
    <>
      {(choices.length > 0 || row.parentId) && (
        <MenuSubmenu label="Parent workspace">
          <MenuRadioGroup
            value={tree.lineage(id)[0] ?? "none"}
            onValueChange={(parentId) => {
              if (parentId !== "none" && !tree.canParent(id, parentId)) return;
              updateLocalWorkspace(scope, id, {
                parentId: parentId === "none" ? undefined : parentId,
              });
            }}
          >
            <MenuRadioItem value="none" label="None" />
            {choices.map((parent) => (
              <MenuRadioItem key={parent.id} value={parent.id} label={parent.name} />
            ))}
          </MenuRadioGroup>
        </MenuSubmenu>
      )}
      {tree.children.has(id) && (
        <MenuItem
          label={row.folded ? "Show child workspaces" : "Hide child workspaces"}
          onSelect={() => updateLocalWorkspace(scope, id, { folded: !row.folded })}
        />
      )}
      <MenuItem
        label={row.sleeping ? "Wake workspace" : "Sleep workspace"}
        disabled={!row.sleeping && !canSleep()}
        reason={
          row.sleeping || canSleep()
            ? undefined
            : "Switch away, save edits and close this workspace’s shells first."
        }
        onSelect={() => {
          const live = currentWorkspace(scope, id);
          if (live && (live.sleeping || canSleep()))
            updateLocalWorkspace(scope, id, { sleeping: !live.sleeping });
        }}
      />
    </>
  );
}
