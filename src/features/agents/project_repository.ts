export type { EditorSymbols } from "./context-panel/editor/symbols/symbol_query";
import { lazy } from "react";
export {
  repositoryCommitAPI,
  type GitCommitChange,
  type GitCommitState,
} from "./context-panel/repository_commits";
export { repositoryConflictAPI } from "./context-panel/repository_conflicts";
export {
  repositoryForgeAPI,
  type ForgeIssue,
  type ForgeIssueComment,
  type ForgePrCheck,
  type ForgePrReviewComment,
  type ForgePullRequest,
  type GitCommitItem,
  type GitDiffFile,
  type GitPatchDiff,
  type GitRepoStatus,
  type GitStatusEntry,
  type ViewedPage,
  type WorkingDiffScope,
} from "./context-panel/repository_forge_api";
export { skillsAndProjectAPI, type MistyJsonConfig } from "./tools/skills_and_project_api";
export { isMarkdownFile, isHtmlFile } from "./context-panel/editor/editor_view_mode";
export const WorkspaceSourcePreview = lazy(
  () => import("./context-panel/editor/WorkspaceSourcePreview"),
);
import { useFilesStore } from "./context-panel/files/files_store";
export function useDirtyChatPaths() {
  return useFilesStore((state) => state.dirtyPaths);
}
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
export { useFavoriteEditor } from "./context-panel/editor/FavoriteEditor";
