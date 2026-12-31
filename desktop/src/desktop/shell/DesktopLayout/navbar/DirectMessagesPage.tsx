import { Navigate } from "react-router-dom";
import { EmptyState, PaneLoading } from "@misty-ui/desktop";
import { useWorkspaceViewShown, type WorkspaceView } from "@/features/app-windows";
import { spaceArtifactsPath, useSpacesStore, useWindowSpace } from "@/features/spaces";
import { DirectMessagesPage as DirectMessages } from "@/features/spaces/sidebar";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspaceTitlePort";

export default function DirectMessagesPage({ tab }: { tab: WorkspaceView }) {
  const space = useWindowSpace();
  const shown = useWorkspaceViewShown();
  const ready = useSpacesStore((s) => s.snapshotReady);
  const library = tab.route.split(/[?#]/)[0] === "/library";
  useWorkspaceViewTitleSafe(tab.id, library ? "Library" : "Direct Messages");
  if (!space)
    return ready ? (
      <EmptyState title="Join or create a Space to start" />
    ) : (
      <PaneLoading label="Opening your Space" />
    );
  // Both only lead to another page, and a hidden tab must not take the window there.
  if (!shown) return null;
  if (library) return <Navigate to={spaceArtifactsPath(space.id)} replace />;
  return <DirectMessages key={space.id} spaceId={space.id} />;
}
