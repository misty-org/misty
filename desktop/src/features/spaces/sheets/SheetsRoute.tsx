import { RoomArtifactPage } from "@/features/spaces/rooms/RoomArtifactPage";
import { SheetsPage } from "./SheetsPage";

export function SheetsRoute(props: {
  spaceId: string;
  artifactId: string;
  workspaceTabId?: string;
}) {
  return (
    <RoomArtifactPage
      {...props}
      kind="sheets"
      render={(artifact) => <SheetsPage key={props.artifactId} artifact={artifact} />}
    />
  );
}
