export {
  DEFAULT_MODEL_SELECTION_GUIDE,
  MODEL_SELECTION_GUIDE_SCOPE,
  findWorkspaceGuideForFolder,
  getModelSelectionGuideState,
  loadModelSelectionGuideState,
  mergeModelSelectionGuides,
  normalizeGuideFolderPath,
  normalizeModelSelectionGuideState,
  readRepoModelGuideFile,
  removeWorkspaceModelSelectionGuide,
  resolveEffectiveModelSelectionGuide,
  setGlobalModelSelectionGuide,
  setWorkspaceModelSelectionGuide,
  syncModelSelectionGuideSnapshot,
  useModelSelectionGuideState,
  type EffectiveModelSelectionGuide,
  type ModelGuideMirrorPayload,
  type ModelSelectionGuideState,
} from "@api/native/modelSelectionGuide";

/**
 * Appends a model selection guide block onto an existing worker brief or prompt context
 * without duplicating it or exceeding the maximum context budget.
 */
export function appendModelSelectionGuideToContext(
  context: string,
  guidePromptBlock: string | undefined,
  maxChars = 7_800,
): string {
  const guide = guidePromptBlock?.trim();
  if (!guide) return context;
  if (context.includes("# Model & agent selection guide")) return context;
  const separator = context.trim() ? "\n\n" : "";
  const available = maxChars - context.length - separator.length;
  if (available < 80) return context;
  const clipped = guide.length > available ? guide.slice(0, available).trimEnd() : guide;
  return `${context}${separator}${clipped}`;
}
