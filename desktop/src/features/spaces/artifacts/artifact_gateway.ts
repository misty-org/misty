import { readFileFromPath } from "@/features/files";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "./artifact_events";
import type { Artifact, ArtifactBytes, ArtifactTags } from "./artifact_types";

async function saveArtifact(
  spaceId: string,
  name: string,
  bytes: ArtifactBytes,
  tags: ArtifactTags = {},
): Promise<Artifact> {
  const made = await artifactsAPI.create(spaceId, name, bytes, tags);
  announceArtifact(made);
  return made;
}

export const artifactGateway = {
  saveArtifact,
  async saveFileAsArtifact(spaceId: string, path: string, name?: string, tags?: ArtifactTags) {
    const file = await readFileFromPath(path);
    return saveArtifact(spaceId, name?.trim() || file.name, file, tags);
  },
  async artifactFile(spaceId: string, id: string): Promise<File> {
    const artifact = await artifactsAPI.get(spaceId, id);
    const blob = await artifactsAPI.content(spaceId, id);
    return new File([blob], artifact.name, { type: artifact.mime || blob.type });
  },
};
