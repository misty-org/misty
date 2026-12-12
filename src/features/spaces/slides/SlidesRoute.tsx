import { RoomArtifactPage } from "@/features/spaces/rooms/RoomArtifactPage";
import { SlidesPage } from "./SlidesPage";

export function SlidesRoute(props: {
  spaceId: string;
  artifactId: string;
  workspaceTabId?: string;
}) {
  return (
    <RoomArtifactPage
      {...props}
      kind="slides"
      render={(artifact) => <SlidesPage key={props.artifactId} artifact={artifact} />}
    />
  );
}
