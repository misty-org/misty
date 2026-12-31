import { Users } from "lucide-react";
import { MenuItem } from "@misty-ui/desktop";
import { useWindowSpace } from "@/features/spaces";
import { shareWorkspace } from "./sharedActions";
import { sharedHere } from "./sharedNative";

/** Shares a private workspace with its Space. A folder without Git can't be, and the row says why. */
export function ShareWorkspaceItem({
  workspaceId,
  name,
  folder,
  isGit,
}: {
  workspaceId: string | undefined;
  name: string;
  folder: string | null | undefined;
  isGit: boolean;
}) {
  const space = useWindowSpace();
  if (!space || !folder || !sharedHere.available()) return null;
  return (
    <MenuItem
      icon={Users}
      label="Share workspace"
      disabled={!isGit}
      reason="Sharing needs a Git project with a remote that everyone can push to"
      onSelect={() => shareWorkspace({ workspaceId, name, folder })}
    />
  );
}
