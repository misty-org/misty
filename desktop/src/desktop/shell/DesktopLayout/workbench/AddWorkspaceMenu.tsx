import {
  Archive,
  ArchiveRestore,
  FolderOpen,
  FolderSearch,
  GitBranch,
  Plus,
  Search,
  Server,
  Users,
} from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  IconButton,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
} from "@misty/ui";
import { spaceWindow, type WorkspaceView } from "@/features/app-windows";
import { revealDestination } from "@/desktop/shell/DesktopLayout/use_shell_navigation";
import type { SharedWorkspace } from "@misty/work/spaces/shared_workspaces";
import { ArchivedSharedMenu } from "./shared/SharedRows";
import { shareWorkspace } from "./shared/shared_actions";
import { sharedHere } from "./shared/shared_native";
import {
  moveWorkspacesToSpace,
  requestWorkspace,
  workspacePath,
  type LocalWorkspaceEntry,
} from "./workspaces/catalog";
import { discoverNestedRepos, pickWorkspaceDirectory } from "./workspaces_helpers";

/** The ways to bring a workspace into the Work sidebar, or back into it. */
export function AddWorkspaceMenu({
  account,
  scope,
  archived,
  archivedShared,
  onOpen,
  onOpenClone,
  onRefreshTrees,
}: {
  account: string;
  scope: string;
  archived: readonly LocalWorkspaceEntry[];
  archivedShared: readonly SharedWorkspace[];
  onOpen(view: WorkspaceView): void;
  onOpenClone(): void;
  onRefreshTrees(): void;
}) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <IconButton label="Add workspace">
          <Plus />
        </IconButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        <MenuItem
          icon={FolderOpen}
          label="Add folder"
          onSelect={() => void pickWorkspaceDirectory(account, scope, onRefreshTrees)}
        />
        <MenuItem
          icon={Server}
          label="Add folder on another computer"
          onSelect={() => void pickWorkspaceDirectory(account, scope, onRefreshTrees, true)}
        />
        <MenuItem icon={GitBranch} label="Clone repository" onSelect={onOpenClone} />
        <MenuItem
          icon={FolderSearch}
          label="Discover nested repos"
          onSelect={() => void discoverNestedRepos(scope, onRefreshTrees)}
        />
        <MenuSeparator />
        <MenuItem
          icon={Plus}
          label="New workspace"
          onSelect={() => requestWorkspace.run(scope, { kind: "new" })}
        />
        {sharedHere.available() && spaceWindow().spaceId ? (
          <MenuItem icon={Users} label="New shared workspace" onSelect={() => shareWorkspace()} />
        ) : null}
        <MenuSeparator />
        <MenuItem
          label="Switch workspace"
          icon={Search}
          onSelect={() => requestWorkspace.run(scope, { kind: "switch" })}
        />
        {!!archived.length && (
          <>
            <MenuSubmenu label="Browse archived" icon={Archive}>
              {archived.map((item) => (
                <MenuItem
                  key={item.id}
                  label={item.leftSpace ? `${item.name}, from ${item.leftSpace}` : item.name}
                  onSelect={() => {
                    revealDestination(workspacePath(null, item.id), onOpen);
                  }}
                />
              ))}
            </MenuSubmenu>
            <MenuSubmenu label="Restore workspace" icon={ArchiveRestore}>
              {archived.map((item) => (
                <MenuItem
                  key={item.id}
                  label={item.leftSpace ? `${item.name}, from ${item.leftSpace}` : item.name}
                  onSelect={() => {
                    moveWorkspacesToSpace(scope, [item.id], spaceWindow().spaceId);
                    revealDestination(workspacePath(null, item.id), onOpen);
                  }}
                />
              ))}
            </MenuSubmenu>
          </>
        )}
        <ArchivedSharedMenu archived={archivedShared} onOpen={onOpen} />
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
