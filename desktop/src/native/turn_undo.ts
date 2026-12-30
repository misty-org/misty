import { hasTauriInternals } from "@/shared/platform/tauri";
import { invoke } from "./invoke";

export interface TurnUndoStatusItem {
  runId: string;
  turnNumber: number;
  fileCount: number;
  artifactCount: number;
  revertedAtMs: number | null;
  engineRolledBack: boolean;
}

export interface TurnUndoFilePreview {
  path: string;
  relative: string;
  place: "chat" | "lent";
  action: "restore" | "recreate" | "delete";
  status: "ready" | "skipped";
  reason?: string;
  laterTurnsAffected: boolean;
}

export interface TurnUndoArtifactPreview {
  id: string;
  spaceId: string;
  beforeVersion: number;
  afterVersion: number;
  action: "restore_version" | "delete";
}

export interface TurnUndoPreview {
  conversationId: string;
  runId: string;
  turnNumber: number;
  folder: string;
  alreadyReverted: boolean;
  revertedAtMs: number | null;
  canUndo: boolean;
  blockedReason?: string;
  files: TurnUndoFilePreview[];
  artifacts: TurnUndoArtifactPreview[];
  canRollbackEngine: boolean;
  engine?: string;
}

export interface TurnUndoItemFailure {
  path: string;
  reason: string;
}

export interface TurnUndoResult {
  conversationId: string;
  runId: string;
  turnNumber: number;
  folder: string;
  revertedAtMs: number;
  restoredFiles: string[];
  skippedFiles: TurnUndoItemFailure[];
  failedFiles: TurnUndoItemFailure[];
  revertedArtifacts: string[];
  failedArtifacts: TurnUndoItemFailure[];
  engineRolledBack: boolean;
  engineRollbackNote?: string;
}

export async function turnUndoStatus(conversationId: string): Promise<TurnUndoStatusItem[]> {
  if (!conversationId || !hasTauriInternals()) return [];
  return invoke<TurnUndoStatusItem[]>("turn_undo_status", { conversationId });
}

export function turnUndoPreview(conversationId: string, runId: string): Promise<TurnUndoPreview> {
  return invoke<TurnUndoPreview>("turn_undo_preview", { conversationId, runId });
}

export function turnUndoApply(
  conversationId: string,
  runId: string,
  options: { revertArtifacts?: boolean; rollbackEngine?: boolean } = {},
): Promise<TurnUndoResult> {
  return invoke<TurnUndoResult>("turn_undo_apply", {
    conversationId,
    runId,
    revertArtifacts: options.revertArtifacts ?? true,
    rollbackEngine: options.rollbackEngine ?? true,
  });
}
