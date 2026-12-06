export { artifactsAPI, mimeOfName, newArtifactId } from "@/features/spaces/api/artifacts";
export {
  announceArtifact,
  announceArtifactDeleted,
  dispatchArtifactEvent,
  onArtifactChange,
  spaceArtifactEvent,
  type ArtifactChange,
} from "./artifact_events";
export { loadSpaceArtifacts, spaceArtifactsNow, useSpaceArtifacts } from "./use_space_artifacts";
export type {
  Artifact,
  ArtifactBytes,
  ArtifactRef,
  ArtifactTags,
  ArtifactVersion,
} from "./artifact_types";
export { spaceArtifactsPath } from "./artifacts_route";
