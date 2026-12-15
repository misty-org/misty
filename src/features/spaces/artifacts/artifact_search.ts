import { useMemo } from "react";
import { useSpaceProjects } from "@/features/spaces/tasks/use_tasks";
import { artifactKind, artifactKindNames, formatArtifactBytes } from "./artifact_kinds";
import { spaceArtifactsPath } from "./artifacts_route";
import type { Artifact } from "./artifact_types";
import { useSpaceArtifacts } from "./use_space_artifacts";

export interface FoundArtifact {
  artifact: Artifact;
  kind: string;
  project: string;
  size: string;
  app: string;
  route: string;
}

export function artifactOpenRoute(
  spaceId: string,
  artifact: Pick<Artifact, "id">,
): { route: string; app: string } {
  return { route: spaceArtifactsPath(spaceId, artifact.id), app: "" };
}

export function useSearchableArtifacts(spaceId: string): {
  artifacts: FoundArtifact[];
  loading: boolean;
} {
  const { artifacts, loaded, error } = useSpaceArtifacts(spaceId);
  const projects = useSpaceProjects(spaceId);
  const found = useMemo(() => {
    if (!spaceId) return [];
    const names = new Map(projects.map((project) => [project.id, project.name]));
    return artifacts.map((artifact) => ({
      artifact,
      kind: artifactKindNames[artifactKind(artifact)],
      project: names.get(artifact.project_id ?? "") ?? "",
      size: formatArtifactBytes(artifact.size),
      ...artifactOpenRoute(spaceId, artifact),
    }));
  }, [spaceId, artifacts, projects]);
  return { artifacts: found, loading: Boolean(spaceId) && !loaded && !error };
}
