// Orca 298e0587 components/artifacts/artifact-list-view.ts and artifact-list-search.ts.
// MIT © 2026 Lovecast Inc. Keep existing Misty project, kind and agent filters.
import { useEffect, useMemo, useState } from "react";
import {
  artifactTypeLabel,
  artifactVisualKind,
  sortArtifacts,
  type ArtifactSortOrder,
} from "./artifact_kinds";
import type { Artifact } from "./artifact_types";

const day = 86_400_000;
export function updatedSince(filter: string, now: number): number | null {
  switch (filter) {
    case "today": {
      const start = new Date(now);
      start.setHours(0, 0, 0, 0);
      return start.getTime();
    }
    case "week":
      return now - 7 * day;
    case "month":
      return now - 30 * day;
    default:
      return null;
  }
}

export function useArtifactList(
  rows: Artifact[],
  projects: Map<string, string[]>,
  options: {
    kindFilter: string[];
    agent: string;
    project: string;
    updated: string;
    needle: string;
    order: ArtifactSortOrder;
    direction: "asc" | "desc";
  },
) {
  const { kindFilter, agent, project, updated, needle, order, direction } = options;
  const [now, refresh] = useState(Date.now);
  useEffect(() => {
    if (updated === "all") return;
    const wake = () => refresh(Date.now());
    wake();
    const timer = window.setInterval(wake, 60_000);
    window.addEventListener("focus", wake);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("focus", wake);
    };
  }, [updated]);
  const start = updatedSince(updated, now);
  return useMemo(
    () =>
      sortArtifacts(
        rows.filter(
          (file) =>
            (!kindFilter.length || kindFilter.includes(artifactVisualKind(file))) &&
            (agent === "all" || file.agent_id === agent) &&
            (project === "all" || projects.get(file.id)?.includes(project)) &&
            (start === null || Date.parse(file.updated_at) >= start) &&
            (!needle ||
              file.name.toLocaleLowerCase().includes(needle) ||
              artifactTypeLabel(file).toLocaleLowerCase().includes(needle)),
        ),
        order,
        direction,
      ),
    [rows, projects, kindFilter, agent, project, start, needle, order, direction],
  );
}
