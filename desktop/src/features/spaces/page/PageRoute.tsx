import { RoomArtifactPage } from "@/features/spaces/rooms/RoomArtifactPage";
import { PageView } from "./PageView";

export function PageRoute(props: { spaceId: string; artifactId: string; workspaceTabId?: string }) {
  return (
    <RoomArtifactPage
      {...props}
      kind="page"
      render={(artifact, rename) => (
        <PageView key={artifact.id} artifact={artifact} onRename={rename} />
      )}
    />
  );
}
