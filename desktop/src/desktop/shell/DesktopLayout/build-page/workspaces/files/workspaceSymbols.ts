import type { EditorSymbols } from "@/features/agents/projectRepository";
import {
  documentKey,
  pendingPaths,
  useWorkspaceDrafts,
  type EditorOwner,
} from "./workspaceDrafts";
import {
  indexWorkspaceFiles,
  searchWorkspaceFiles,
  readWorkspaceText,
  validRelative,
} from "./workspaceFilesHelpers";

export function workspaceSymbols(
  owner: EditorOwner,
  relative: string,
  open: EditorSymbols["open"],
): EditorSymbols {
  return {
    relative,
    index: () => indexWorkspaceFiles(owner),
    read: (path) => readWorkspaceText(owner, path),
    search: (query, caseSensitive, include) =>
      searchWorkspaceFiles(owner, query, {
        // Verify identifier boundaries in syntax trees. Text word boundaries
        // miss JS names beginning with $ and several non-ASCII identifiers.
        wholeWord: false,
        caseSensitive,
        include,
        regex: false,
        exclude: "",
      }),
    drafts() {
      const drafts = useWorkspaceDrafts.getState().drafts;
      const result = new Map<string, string>();
      for (const path of pendingPaths(drafts, owner)) {
        const draft = drafts.get(documentKey(owner, path));
        if (draft && validRelative(path)) result.set(path, draft.text);
      }
      return result;
    },
    open({ relative, line, column }) {
      if (validRelative(relative)) open({ relative, line, column });
    },
  };
}
