// Keep existing Misty project and kind filters.
import { libraryMatches, updatedSince } from "@misty/work/files/library_list";
import { useEffect, useMemo, useState } from "react";
import { artifactVisualKind, sortArtifacts, type ArtifactSortOrder } from "./artifact_kinds";
import type { Artifact } from "./artifact_types";

export { updatedSince };

export function useArtifactList(
  rows: Artifact[],
  options: {
    kindFilter: string[];
    project: string;
    updated: string;
    needle: string;
    order: ArtifactSortOrder;
    direction: "asc" | "desc";
  },
) {
  const { kindFilter, project, updated, needle, order, direction } = options;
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
            (project === "all" || file.project_id === project) &&
            (start === null || Date.parse(file.updated_at) >= start) &&
            libraryMatches(file, needle),
        ),
        order,
        direction,
      ),
    [rows, kindFilter, project, start, needle, order, direction],
  );
}
