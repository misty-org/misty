import { X } from "lucide-react";
import { IconButton } from "@misty/ui";
import { dockLeaves, useWorkspaceStore } from "@/features/app-windows";

/** Closes this side of a split, at the end of its header. Nothing while the page isn't split. */
export function CloseSplit({ tabId }: { tabId?: string }) {
  const paneId = useWorkspaceStore((state) => {
    const leaves = dockLeaves(state.layout.root);
    if (!tabId || leaves.length < 2) return undefined;
    return leaves.find((leaf) => leaf.views.some((view) => view.id === tabId))?.id;
  });
  if (!paneId) return null;
  return (
    <IconButton
      label="Close split"
      variant="quiet"
      className="text-cream-muted"
      onClick={() => useWorkspaceStore.getState().closePane(paneId)}
    >
      <X />
    </IconButton>
  );
}
