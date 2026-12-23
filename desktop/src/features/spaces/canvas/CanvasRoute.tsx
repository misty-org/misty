import { RoomArtifactPage } from "@/features/spaces/rooms/RoomArtifactPage";
import { CanvasPage } from "./CanvasPage";

export function CanvasRoute(props: {
  spaceId: string;
  artifactId: string;
  workspaceTabId?: string;
}) {
  return (
    <RoomArtifactPage
      {...props}
      kind="canvas"
      render={(artifact, rename) => (
        <CanvasPage key={artifact.id} artifact={artifact} onRename={rename} />
      )}
    />
  );
}
