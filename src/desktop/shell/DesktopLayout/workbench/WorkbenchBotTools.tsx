import { ListTree, Plus, UsersRound } from "lucide-react";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { IconButton } from "@misty/ui";
import type { WorkspaceView } from "@/features/app-windows";
import { localPagePath } from "@/desktop/shell/DesktopLayout/shell_modes";
import { openSidebarRoute } from "@/desktop/shell/DesktopLayout/space_navigation";

export function WorkbenchBotTools({
  spaceId,
  onOpen,
  onAdd,
}: {
  spaceId: string;
  onOpen(view: WorkspaceView): void;
  onAdd(): void;
}) {
  return (
    <>
      {spaceId && hasTauriInternals() && (
        <IconButton
          label="Bot groups"
          onClick={(event) =>
            openSidebarRoute(localPagePath(spaceId, "workbench") + "?botRoom=list", onOpen, event)
          }
        >
          <UsersRound />
        </IconButton>
      )}
      {spaceId && (
        <IconButton
          label="Browse agent threads"
          onClick={(event) =>
            openSidebarRoute(localPagePath(spaceId, "agent-threads"), onOpen, event)
          }
        >
          <ListTree />
        </IconButton>
      )}
      <IconButton label="New bot" onClick={onAdd}>
        <Plus />
      </IconButton>
    </>
  );
}
