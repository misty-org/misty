export {
  callProjectAccess,
  createProjectAccess,
  resolveProjectTarget,
  type ProjectAccessClient,
  type ProjectDirEntry,
  type ProjectFileContent,
  type ProjectGitActionPreview,
  type ProjectGitAvailability,
  type ProjectGitBisectStatus,
  type ProjectGitBlameLine,
  type ProjectGitBranchesSnapshot,
  type ProjectGitBranchInfo,
  type ProjectGitCommitDetail,
  type ProjectGitCommitFileChange,
  type ProjectGitCommitSummary,
  type ProjectGitFileDiffDetail,
  type ProjectGitLfsStatus,
  type ProjectGitLostCommit,
  type ProjectGitMutationResult,
  type ProjectGitPreviewRequest,
  type ProjectGitRebaseStatus,
  type ProjectGitRebaseStep,
  type ProjectGitRecoveryPoint,
  type ProjectGitRemoteInfo,
  type ProjectGitStashEntry,
  type ProjectGitStatusEntry,
  type ProjectGitStatusSnapshot,
  type ProjectGitSubmoduleItem,
  type ProjectGitTagInfo,
  type ProjectGitWorktreeItem,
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
export { useEditorFileGit } from "./EditorFileGitHost";
export { EditorHistoryBlock } from "./EditorHistoryBlock";
export { EditorGitManagerDialog, type GitManagerTab } from "./EditorGitManagerDialog";
export { EditorRebaseDialog } from "./EditorRebaseDialog";
export { MissingGitBanner } from "./MissingGitBanner";

export {
  carryChange,
  mergeTextThreeWay,
  type MergeConflictRange,
  type ThreeWayMergeResult,
} from "@misty/work/project/three_way_merge";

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
  agentChanged,
  fileSeen,
  finishAgentReview,
  getAgentReview,
  otherChanged,
  restoreAgentReview,
  useAgentReviewStore,
  type AgentReview,
  type AgentRun,
} from "@misty/work/project/agent_review_store";

export {
  useEditorCodeAi,
  type EditorInlineFallbackRequest,
  type EditorReviewActions,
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
} from "@misty/work/project/editor_lsp_types";

export {
  isProjectLspTrusted,
  setProjectLspTrusted,
  useEditorLspTrust,
  useLspBannerDismissed,
} from "./editor_lsp_trust";

export {
  clearLanguageDiagnostics,
  clearTargetDiagnostics,
  lspStatusKey,
  publishLspDiagnostics,
  selectTargetDiagnostics,
  setLspServerStatus,
  useEditorDiagnosticsStore,
} from "@misty/work/project/editor_diagnostics_store";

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

export {
  applyTextEdits,
  StaleEditError,
  type LspTextEdit,
} from "@misty/work/project/lsp_text_edits";
export type { CodeFileEdit, CodePlace } from "@misty/work/project/lsp_replies";
export { CodePlacesList } from "./CodePlacesList";
export { useEditorCodeLsp } from "./EditorCodeLspHost";
export { EditorProblemsBlock } from "./EditorProblemsBlock";
export { EditorRemoteBanner } from "./EditorRemoteBanner";
export { needsSshSetup, SshSetup } from "./SshSetup";
export {
  allowSshFolder,
  installSshProjectHost,
  isOfflineError,
  listDeviceFolders,
  listSshFolders,
  RELAY_CHUNK_BYTES,
  RemoteHostOfflineError,
  sendDeviceProjectCall,
  splitPayloadChunks,
  RemoteProjectError,
  onHostBack,
  useRemoteTargetHealth,
  useSshHealthStore,
  type OpenFolder,
  type RemoteTargetHealth,
  type SshFolders,
  type SshHostInstallResult,
  type SshHostProbe,
} from "./remote_project_transport";
export {
  answerIsMissing,
  askHost,
  filesForHost,
  filesProblem,
  hostLabel,
  reachHost,
  streamFromHost,
  textForHost,
  untilHostBack,
  type HostFile,
} from "./host_requests";
export type { ProjectRunFiles, ProjectRunSteps } from "@misty/work/project/project_runs";
