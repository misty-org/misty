import { Columns2 } from "lucide-react";
import { MenuItem } from "@misty-ui/desktop";
import type { WorkspaceView } from "@/features/app-windows";
import { openWorkspaceRouteIn } from "@/desktop/shell/DesktopLayout/navbar/spaceNavigation";

type Open = (view: WorkspaceView) => void;

export function OpenElsewhere({ route, onOpen }: { route: string; onOpen: Open }) {
  return (
    <MenuItem
      icon={Columns2}
      label="Open beside"
      onSelect={() => openWorkspaceRouteIn(route, "right", onOpen)}
    />
  );
}
