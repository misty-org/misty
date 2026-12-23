import { useCallback, useMemo } from "react";
import type { WorkspaceFileSearch } from "@misty/ui";
import { findNameMatches, prepareFileNameFilterPaths } from "./explorer_name_matches";
import { isMarkdownFile } from "@/features/agents/project_repository";
import { indexWorkspaceFiles, searchWorkspaceFiles, workspaceMatches } from "./workspace_files";
import type { EditorOwner } from "./workspace_drafts";
import type { EditorTarget } from "./editor_tabs";

export function useWorkspaceSearch(
  owner: EditorOwner,
  open: (file: EditorTarget) => void,
  history?: { recent(): readonly string[] },
) {
  const loadRecent = useCallback(async () => {
    const recent = history?.recent() ?? [];
    if (!recent.length) return [];
    const eligible = new Set(await indexWorkspaceFiles(owner));
    return recent.filter((path) => eligible.has(path));
  }, [owner, history]);
  const search = useMemo<WorkspaceFileSearch>(
    () => ({
      async markdown() {
        const files = (await indexWorkspaceFiles(owner)).filter(isMarkdownFile);
        const recent = history?.recent() ?? [];
        return (text: string) => workspaceMatches(text, files, recent).map((item) => item.relative);
      },
      async index() {
        const candidates = prepareFileNameFilterPaths(await indexWorkspaceFiles(owner));
        return (query, limit) => findNameMatches({ candidates, query, limit });
      },
      search: (query, filters) => searchWorkspaceFiles(owner, query, filters),
      onOpen: (relative, line, column) => open({ relative, line, column }),
    }),
    [owner, open, history],
  );
  return { search, loadRecent };
}
