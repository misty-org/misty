import { ErrorState, PaneLoading } from "@misty/ui";
import { ArtifactDetails } from "./ArtifactDetails";
import { useArtifactManage } from "./artifact_access";
import { useArtifactNames } from "./use_artifact_names";
import { useSpaceArtifacts } from "./use_space_artifacts";

export function ArtifactVersionPanel({
  spaceId,
  artifactId,
  version,
  onClose,
}: {
  spaceId: string;
  artifactId: string;
  version: number;
  onClose(): void;
}) {
  const { artifacts, loaded, error, retry } = useSpaceArtifacts(spaceId);
  const names = useArtifactNames(spaceId);
  const manages = useArtifactManage(spaceId);
  const artifact = artifacts.find((item) => item.id === artifactId);
  if (artifact)
    return (
      <ArtifactDetails
        key={`${artifact.id}:${version}`}
        artifact={artifact}
        names={names}
        manages={manages(artifact)}
        version={version}
        onClose={onClose}
      />
    );
  if (!loaded && !error) return <PaneLoading label="Opening the artifact" />;
  return (
    <ErrorState
      title="The artifact couldn't open"
      line={error || "It isn't among this Project's artifacts."}
      action={{ label: "Try again", variant: "secondary", onClick: retry }}
    />
  );
}
