export type { EditorSymbols } from "./context-panel/editor/symbols/symbolQuery";
import { lazy } from "react";
export {
  repositoryCommitAPI,
  type GitCommitChange,
  type GitCommitState,
} from "./context-panel/repositoryCommits";
export { repositoryConflictAPI } from "./context-panel/repositoryConflicts";
export {
  repositoryForgeAPI,
  type ForgeIssue,
  type ForgePrReviewComment,
  type ForgePullRequest,
  type GitCommitItem,
  type GitPatchDiff,
  type GitRepoStatus,
  type GitSubmoduleInfo,
  type WorkingDiffScope,
} from "./context-panel/repositoryForgeApi";
export { skillsAndProjectAPI, type MistyJsonConfig } from "./tools/skillsAndProjectApi";
export { useFavoriteEditor } from "./context-panel/editor/FavoriteEditor";
export { isMarkdownFile, isHtmlFile } from "./context-panel/editor/editorViewMode";
export const WorkspaceSourcePreview = lazy(
  () => import("./context-panel/editor/WorkspaceSourcePreview"),
);
import { useFilesStore } from "./context-panel/files/filesStore";
export function hasDirtyChatEditors() {
  return Object.keys(useFilesStore.getState().dirtyPaths).length > 0;
}
function normalizedPath(path: string) {
  return path.replaceAll("\\", "/").normalize("NFC").toLowerCase();
}
export function isChatEditorDirty(path: string) {
  const same = normalizedPath(path);
  return Object.keys(useFilesStore.getState().dirtyPaths).some(
    (open) => normalizedPath(open) === same,
  );
}

export function hasPendingChatEditsIn(root: string) {
  const prefix = normalizedPath(root).replace(/\/+$/, "") + "/";
  return Object.keys(useFilesStore.getState().dirtyPaths).some((path) =>
    normalizedPath(path).startsWith(prefix),
  );
}
