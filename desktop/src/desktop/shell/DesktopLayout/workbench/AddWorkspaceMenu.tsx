import {
  ArchiveRestore,
  FolderOpen,
  FolderSearch,
  GitBranch,
  Plus,
  Search,
  Server,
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
import type { WorkspaceView } from "@/features/app-windows";
import { revealDestination } from "@/desktop/shell/DesktopLayout/use_shell_navigation";
import {
  requestWorkspace,
  updateLocalWorkspace,
  workspacePath,
  type LocalWorkspaceEntry,
} from "./workspaces/catalog";
import { discoverNestedRepos, pickWorkspaceDirectory } from "./workspaces_helpers";

/** The ways to bring a workspace into the Work sidebar, or back into it. */
export function AddWorkspaceMenu({
  account,
  scope,
  archived,
  onOpen,
  onOpenClone,
  onRefreshTrees,
}: {
  account: string;
  scope: string;
  archived: readonly LocalWorkspaceEntry[];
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
        <MenuSeparator />
        <MenuItem
          label="Switch workspace"
          icon={Search}
          onSelect={() => requestWorkspace.run(scope, { kind: "switch" })}
        />
        {!!archived.length && (
          <MenuSubmenu label="Restore workspace" icon={ArchiveRestore}>
            {archived.map((item) => (
              <MenuItem
                key={item.id}
                label={item.name}
                onSelect={() => {
                  updateLocalWorkspace(scope, item.id, { archived: false });
                  revealDestination(workspacePath(null, item.id), onOpen);
                }}
              />
            ))}
          </MenuSubmenu>
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
