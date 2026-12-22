import { Navigate } from "react-router-dom";
import { EmptyState, PaneLoading } from "@misty/ui";
import { useAuth } from "@/features/account";
import { useWorkspaceViewFocused, type WorkspaceView } from "@/features/app-windows";
import { spaceArtifactsPath, useSpacesStore } from "@/features/spaces";
import { useAccountDirectory } from "@/features/spaces/messages";
import { MyLibrary } from "@/features/spaces/personal";
import { libraryShareId } from "@/shared/lib/library_share_route";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import DirectMessages from "@/features/spaces/chat/sidebar/DirectMessagesPage";

export default function DirectMessagesPage({ tab }: { tab: WorkspaceView }) {
  const focused = useWorkspaceViewFocused();
  const { user } = useAuth();
  const directory = useAccountDirectory(user?.id ?? "");
  const spaces = useSpacesStore((s) => s.spaces);
  const spacesReady = useSpacesStore((s) => s.snapshotReady);
  const path = tab.route.split(/[?#]/)[0];
  const share = path === "/library" ? libraryShareId(tab.route) : undefined;
  useWorkspaceViewTitleSafe(tab.id, path === "/library" ? "Library" : "");
  if (path === "/library") {
    if (share) {
      return <MyLibrary key={JSON.stringify([directory.owner, share])} initialGrant={share} />;
    }
    if (spaces[0]) {
      return <Navigate to={spaceArtifactsPath(spaces[0].id)} replace />;
    }
    if (!spacesReady) return <PaneLoading label="Opening Library" />;
    return <EmptyState title="No Spaces yet" line="Create or join a Space to use Library." />;
  }

  return <DirectMessages route={tab.route} tabId={tab.id} focused={focused} />;
}
