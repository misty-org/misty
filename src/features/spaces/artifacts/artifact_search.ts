import { useMemo } from "react";
import { appRoute } from "@/features/spaces/apps/app_routes";
import { acceptsFile } from "@/features/spaces/apps/space_app_files";
import { runsHere, useRegistryApps } from "@/features/spaces/apps/third_party_apps";
import { useInstalledApps } from "@/features/spaces/apps/use_installed_apps";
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

interface Opener {
  id: string;
  name: string;
  opens: string[];
}

const opensOf = (value: unknown): string[] =>
  Array.isArray(value) ? value.filter((kind): kind is string => typeof kind === "string") : [];

export function artifactOpenRoute(
  spaceId: string,
  artifact: Pick<Artifact, "id" | "mime" | "name">,
  openers: readonly Opener[],
): { route: string; app: string } {
  const app = openers.find((each) => acceptsFile(each.opens, artifact.mime, artifact.name));
  if (!app) return { route: spaceArtifactsPath(spaceId, artifact.id), app: "" };
  return {
    route: `${appRoute(spaceId, app.id)}?${new URLSearchParams({ file: artifact.id })}`,
    app: app.name,
  };
}

function useArtifactOpeners(): Opener[] {
  const { apps } = useInstalledApps();
  const registry = useRegistryApps();
  return useMemo(() => {
    const installed = new Set((apps ?? []).map((app) => app.app_id));
    return registry
      .filter((entry) => installed.has(entry.id) && runsHere(entry))
      .map((entry) => ({ id: entry.id, name: entry.name, opens: opensOf(entry.manifest.opens) }))
      .filter((opener) => opener.opens.length > 0)
      .sort((a, b) => a.name.localeCompare(b.name));
  }, [apps, registry]);
}

export function useSearchableArtifacts(spaceId: string): {
  artifacts: FoundArtifact[];
  loading: boolean;
} {
  const { artifacts, loaded, error } = useSpaceArtifacts(spaceId);
  const projects = useSpaceProjects(spaceId);
  const openers = useArtifactOpeners();
  const found = useMemo(() => {
    if (!spaceId) return [];
    const names = new Map(projects.map((project) => [project.id, project.name]));
    return artifacts.map((artifact) => ({
      artifact,
      kind: artifactKindNames[artifactKind(artifact)],
      project: names.get(artifact.project_id) ?? "",
      size: formatArtifactBytes(artifact.size),
      ...artifactOpenRoute(spaceId, artifact, openers),
    }));
  }, [spaceId, artifacts, projects, openers]);
  return { artifacts: found, loading: Boolean(spaceId) && !loaded && !error };
}
