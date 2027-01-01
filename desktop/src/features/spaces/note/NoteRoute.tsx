import { RoomArtifactPage } from "@features/spaces/rooms/RoomArtifactPage";
import { NoteView } from "./NoteView";

export function NoteRoute(props: { spaceId: string; artifactId: string; workspaceTabId?: string }) {
  return (
    <RoomArtifactPage
      {...props}
      kind="page"
      render={(artifact, rename) => (
        <NoteView key={artifact.id} artifact={artifact} onRename={rename} />
      )}
    />
  );
}
