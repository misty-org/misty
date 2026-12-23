import { RoomArtifactPage } from "@/features/spaces/rooms/RoomArtifactPage";
import { WhiteboardPage } from "./WhiteboardPage";

export function WhiteboardRoute(props: {
  spaceId: string;
  artifactId: string;
  workspaceTabId?: string;
}) {
  return (
    <RoomArtifactPage
      {...props}
      kind="whiteboard"
      render={(artifact, rename) => (
        <WhiteboardPage key={artifact.id} artifact={artifact} onRename={rename} />
      )}
    />
  );
}
