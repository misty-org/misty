import { ListRow } from "@misty/ui";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { spaceArtifactsPath } from "@/features/spaces/artifacts/artifacts_route";
import { useSpaceArtifacts } from "@/features/spaces/artifacts/use_space_artifacts";
import { artifactKind, artifactKindIcons } from "@/features/spaces/artifacts/artifact_kinds";

export function TaskArtifacts({ spaceId, threadId }: { spaceId: string; threadId: string }) {
  const uploaded = useSpaceArtifacts(spaceId).artifacts.filter(
    (artifact) => artifact.thread_id === threadId,
  );
  return (
    <>
      {uploaded.map((artifact) => (
        <ListRow
          key={artifact.id}
          leading={artifactKindIcons[artifactKind(artifact)]}
          label={artifact.name}
          description={`Version ${artifact.current_version}`}
          onOpen={() => requestOpenRoute(spaceArtifactsPath(spaceId, artifact.id))}
        />
      ))}
    </>
  );
}
