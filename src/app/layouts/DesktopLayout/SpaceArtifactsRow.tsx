import { spaceIcons } from "@misty/ui";
import type { WorkspaceView } from "@/features/app-windows";
import { spaceArtifactsPath } from "@/features/spaces";
import { SidebarRow } from "./SidebarRow";
import { openWorkspaceRoute } from "./space_navigation";

const ArtifactsIcon = spaceIcons.artifacts;

export function SpaceArtifactsRow({
  spaceId,
  route,
  onOpen,
}: {
  spaceId: string;
  route: string;
  onOpen(view: WorkspaceView): void;
}) {
  const target = spaceArtifactsPath(spaceId);
  return (
    <SidebarRow
      current={route.split("?")[0] === target}
      icon={<ArtifactsIcon aria-hidden="true" />}
      label="Artifacts"
      onOpen={() => openWorkspaceRoute(target, onOpen)}
    />
  );
}
