import { useMemo } from "react";
import { useSpaceTeams } from "@/features/spaces/tasks/use_tasks";
import { libraryItemPath } from "@/features/spaces/rooms/room_kinds";
import { artifactTypeLabel, formatArtifactBytes } from "./artifact_kinds";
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

export function useSearchableArtifacts(spaceId: string): {
  artifacts: FoundArtifact[];
  loading: boolean;
} {
  const { artifacts, loaded, error } = useSpaceArtifacts(spaceId);
  const teams = useSpaceTeams(spaceId);
  const found = useMemo(() => {
    if (!spaceId) return [];
    const names = new Map(teams.map((team) => [team.id, team.name]));
    return artifacts.map((artifact) => ({
      artifact,
      kind: artifact.notebook ? "Notebook" : artifactTypeLabel(artifact),
      project: names.get(artifact.project_id ?? "") ?? "",
      size: formatArtifactBytes(artifact.size),
      app: "",
      route: libraryItemPath(artifact),
    }));
  }, [spaceId, artifacts, teams]);
  return { artifacts: found, loading: Boolean(spaceId) && !loaded && !error };
}
