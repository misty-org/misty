export {
  callProjectAccess,
  createProjectAccess,
  resolveProjectTarget,
  type ProjectAccessClient,
  type ProjectDirEntry,
  type ProjectFileContent,
  type ProjectGitActionPreview,
  type ProjectGitAvailability,
  type ProjectGitBranchesSnapshot,
  type ProjectGitBranchInfo,
  type ProjectGitCommitDetail,
  type ProjectGitCommitFileChange,
  type ProjectGitCommitSummary,
  type ProjectGitFileDiffDetail,
  type ProjectGitMutationResult,
  type ProjectGitPreviewRequest,
  type ProjectGitRecoveryPoint,
  type ProjectGitRemoteInfo,
  type ProjectGitSavedRef,
  type ProjectGitStashEntry,
  type ProjectGitStatusEntry,
  type ProjectGitStatusSnapshot,
  type ProjectGitTagInfo,
  type ProjectIndexEntry,
  type ProjectRequest,
  type ProjectResponse,
  type ProjectSearchHit,
  type ProjectSearchOptions,
  type ProjectTarget,
} from "./project_access";

export {
  blockSideOf,
  createDefaultEditorLayout,
  DEFAULT_EDITOR_LAST_SIDE,
  DEFAULT_EDITOR_SIZES,
  EDITOR_LAYOUT_PRESETS,
  editorLayoutKey,
  matchingPresetName,
  moveBlockInAreas,
  removeBlockFromAreas,
  useEditorWorkspaceLayout,
  type EditorBlockId,
  type EditorLayoutPresetName,
  type EditorWorkspaceLayout,
} from "./editor_layout_store";

export { EditorDiffTab, type EditorReviewTab } from "./EditorDiffTab";
export { EditorHistoryBlock } from "./EditorHistoryBlock";
export { EditorGitManagerDialog, type GitManagerTab } from "./EditorGitManagerDialog";
export { GitActionPreviewDialog } from "./GitActionPreviewDialog";
export { MissingGitBanner } from "./MissingGitBanner";

export {
  mergeTextThreeWay,
  type MergeConflictRange,
  type ThreeWayMergeResult,
} from "./three_way_merge";

export {
  canSendToOpenRouter,
  CURATED_OPENROUTER_MODELS,
  DEFAULT_EDITOR_AI_SETTINGS,
  getCachedOpenRouterHasKey,
  isSensitiveFilePath,
  openRouterClearKey,
  openRouterComplete,
  openRouterModels,
  openRouterSetKey,
  openRouterSpending,
  openRouterStatus,
  useEditorAiSettings,
  useOpenRouterHasKey,
  type EditorAiSettings,
  type OpenRouterCompleteRequest,
  type OpenRouterCompleteResponse,
  type OpenRouterModel,
  type OpenRouterSpending,
  type OpenRouterStatus,
} from "./editor_ai_settings";

export { OpenRouterSettingsSection } from "./OpenRouterSettingsSection";

export {
  clearAgentReview,
  getAgentReview,
  recordAgentEdit,
  useAgentReviewStore,
  type AgentEditReview,
} from "./agent_review_store";

export {
  useEditorCodeAi,
  type EditorInlineFallbackRequest,
  type EditorSelectionContext,
} from "./EditorCodeAiHost";

export {
  detectLspLanguage,
  filePathToUri,
  lspLanguageDisplayName,
  lspLanguageId,
  projectTargetKey,
  uriToRelativePath,
  type EditorLspPayload,
  type LspEvent,
  type LspInstallResult,
  type LspLanguage,
  type LspServerStatus,
  type LspState,
} from "./editor_lsp_types";

export {
  isProjectLspTrusted,
  setProjectLspTrusted,
  useEditorLspTrust,
  useLspBannerDismissed,
} from "./editor_lsp_trust";

export {
  clearTargetDiagnostics,
  lspStatusKey,
  publishLspDiagnostics,
  selectTargetDiagnostics,
  setLspServerStatus,
  useEditorDiagnosticsStore,
} from "./editor_diagnostics_store";

export {
  acquireLspClient,
  createLspFileExtension,
  EDITOR_LSP_EVENT,
  lspInstall,
  lspSend,
  lspStart,
  lspStatus,
  lspStop,
  restartLspClient,
  type OpenFileTarget,
} from "./editor_lsp_manager";

export { useEditorCodeLsp } from "./EditorCodeLspHost";
export { EditorProblemsBlock } from "./EditorProblemsBlock";
