import { Navigate } from "react-router-dom";
import { EmptyState, PaneLoading } from "@misty/ui";
import type { WorkspaceView } from "@/features/app-windows";
import { spaceArtifactsPath, useSpacesStore } from "@/features/spaces";
import { DirectMessagesPage as DirectMessages } from "@/features/spaces/chat/sidebar/DirectMessagesPage";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import { usePageSpaceContext } from "./page_space_context";

export default function DirectMessagesPage({ tab }: { tab: WorkspaceView }) {
  const { chatsSpaceId } = usePageSpaceContext();
  const spaces = useSpacesStore((s) => s.spaces);
  const ready = useSpacesStore((s) => s.snapshotReady);
  const library = tab.route.split(/[?#]/)[0] === "/library";
  useWorkspaceViewTitleSafe(tab.id, library ? "Library" : "Direct Messages");
  const space = spaces.find((item) => item.id === chatsSpaceId) ?? spaces[0];
  if (!space)
    return ready ? (
      <EmptyState title="No Spaces yet" />
    ) : (
      <PaneLoading label="Opening your Space" />
    );
  if (library) return <Navigate to={spaceArtifactsPath(space.id)} replace />;
  return <DirectMessages spaceId={space.id} />;
}
