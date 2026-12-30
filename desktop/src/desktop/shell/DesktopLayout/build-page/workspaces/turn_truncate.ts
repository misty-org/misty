import type { GlobalAiMessage } from "@misty/work/conversation/conversation_types";
import type { ConversationTurn } from "@misty/work/conversation/saved_turns";
import { turnStartedAt } from "@misty/work/conversation/saved_turns";
import { notify } from "@misty/ui";
import { invoke } from "@/native/invoke";
import { turnUndoApply, turnUndoStatus, type TurnUndoStatusItem } from "@/native/turn_undo";
import { useTurnItemsStore } from "@/features/agents/transcript";
import { recordTurnUndone, refreshTurnUndoStatus } from "@/features/agents/transcript";
import { checkoutChanged, checkoutFilesChanged } from "@/shared/lib/checkout_updates";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { failureText } from "@/desktop/shell/DesktopLayout/build-page/worktrees";
import { nativeSessionId } from "./run_prompt";
import {
  runStreamedLength,
  useWorkspaceStructuredSessionStore,
} from "./workspace_structured_session_store";

export interface TurnTruncateImpact {
  targetRunId: string;
  cutoffIndex: number;
  removedTurnCount: number;
  laterTurnCount: number;
  changedFileCount: number;
  changedArtifactCount: number;
  hasSnapshots: boolean;
}

interface ConversationTruncateResult {
  conversationId: string;
  removedTurns: number;
  remainingTurns: number;
  engineRolledBack: boolean;
  engineReset: boolean;
  note?: string;
}

export interface TruncateConversationParams {
  account: string;
  conversationId: string;
  workspaceId: string;
  folder?: string;
  runs: readonly ConversationTurn[];
  message: GlobalAiMessage;
  revertFiles?: boolean;
  revertArtifacts?: boolean;
}

export interface TruncateConversationOutcome {
  targetRunId: string;
  removedCount: number;
  remainingCount: number;
  restoredFiles: string[];
  revertedArtifacts: string[];
  skippedFiles: number;
  failedItems: string[];
  engineRolledBack: boolean;
  engineReset: boolean;
}

/**
 * Resolves the run ID of the turn owning `message`.
 * Assistant messages carry `invocationId`; user prompt messages encode `prompt:<runId>`.
 */
export function resolveMessageRunId(
  message: GlobalAiMessage,
  runs: readonly ConversationTurn[],
): string | undefined {
  if (!runs.length) return message.invocationId;
  const knownIds = new Set(runs.map((turn) => turn.run.id));

  if (message.invocationId && knownIds.has(message.invocationId)) {
    return message.invocationId;
  }
  if (message.id.startsWith("prompt:")) {
    const candidate = message.id.slice("prompt:".length);
    if (knownIds.has(candidate)) return candidate;
  }
  if (message.id.startsWith("assistant:")) {
    const candidate = message.id.slice("assistant:".length);
    if (knownIds.has(candidate)) return candidate;
  }

  // Fallback: match by timestamp and/or prompt text for imported or synthetic messages.
  const targetMs = Date.parse(message.createdAt);
  if (Number.isFinite(targetMs)) {
    for (let i = runs.length - 1; i >= 0; i -= 1) {
      const turn = runs[i]!;
      const started = turnStartedAt(turn);
      if (Math.abs(started - targetMs) <= 2_000) {
        if (message.role !== "user" || turn.run.prompt.trim() === message.content.trim()) {
          return turn.run.id;
        }
      }
    }
  }
  if (message.role === "user") {
    const trimmed = message.content.trim();
    for (let i = runs.length - 1; i >= 0; i -= 1) {
      if (runs[i]!.run.prompt.trim() === trimmed) return runs[i]!.run.id;
    }
  }
  return undefined;
}

/**
 * Computes how many turns, changed files, and artifacts would be affected by editing or deleting
 * `message` and every turn after it.
 */
export async function inspectTurnTruncateImpact(params: {
  account: string;
  conversationId: string;
  workspaceId: string;
  runs: readonly ConversationTurn[];
  message: GlobalAiMessage;
}): Promise<TurnTruncateImpact> {
  const { account, conversationId, workspaceId, runs, message } = params;
  const targetRunId = resolveMessageRunId(message, runs);
  const cutoffIndex = targetRunId ? runs.findIndex((turn) => turn.run.id === targetRunId) : -1;

  if (!targetRunId || cutoffIndex < 0) {
    return {
      targetRunId: targetRunId ?? "",
      cutoffIndex: -1,
      removedTurnCount: 0,
      laterTurnCount: 0,
      changedFileCount: 0,
      changedArtifactCount: 0,
      hasSnapshots: false,
    };
  }

  const affected = runs.slice(cutoffIndex);
  const affectedIds = new Set(affected.map((turn) => turn.run.id));
  let changedFileCount = 0;
  let changedArtifactCount = 0;

  if (hasTauriInternals()) {
    try {
      const nativeId = await nativeSessionId({ account, workspaceId, conversationId });
      const statuses = await turnUndoStatus(nativeId);
      for (const item of statuses) {
        if (!affectedIds.has(item.runId) || item.revertedAtMs != null) continue;
        changedFileCount += item.fileCount;
        changedArtifactCount += item.artifactCount;
      }
    } catch {
      // Best-effort snapshot inspection; editing/deleting still works without snapshots.
    }
  }

  return {
    targetRunId,
    cutoffIndex,
    removedTurnCount: affected.length,
    laterTurnCount: Math.max(0, affected.length - 1),
    changedFileCount,
    changedArtifactCount,
    hasSnapshots: changedFileCount > 0 || changedArtifactCount > 0,
  };
}

function isHarmlessNothingToUndo(cause: unknown): boolean {
  const text = failureText(cause).toLowerCase();
  return (
    text.includes("no pre-turn snapshot") ||
    text.includes("already been undone") ||
    text.includes("nothing from this turn could be restored")
  );
}

/**
 * Truncates `message`'s turn and every later turn from:
 * 1. Disk files & Space Library artifacts (newest-first via `turnUndoApply`, only if `revertFiles` is true)
 * 2. Local SQLite `conversation_turns` + native engine context/session (`conversation_turns_truncate`)
 * 3. Live frontend Zustand stores (`useWorkspaceStructuredSessionStore`, `useTurnItemsStore`, `runStreamedLength`)
 */
export async function truncateConversationFromMessage(
  params: TruncateConversationParams,
): Promise<TruncateConversationOutcome> {
  const {
    account,
    conversationId,
    workspaceId,
    folder,
    runs,
    message,
    revertFiles = false,
    revertArtifacts = true,
  } = params;

  const storeState = useWorkspaceStructuredSessionStore.getState();
  const currentSession = storeState.sessions[conversationId];
  if (currentSession?.activeRunId) {
    throw new Error("Wait for the current turn to finish first.");
  }

  const effectiveRuns = currentSession?.runs.length ? currentSession.runs : runs;
  const targetRunId = resolveMessageRunId(message, effectiveRuns);
  if (!targetRunId) {
    throw new Error("Couldn’t locate that message in this conversation.");
  }
  const cutoffIndex = effectiveRuns.findIndex((turn) => turn.run.id === targetRunId);
  if (cutoffIndex < 0) {
    throw new Error("Couldn’t locate that message in this conversation.");
  }

  const keptRuns = effectiveRuns.slice(0, cutoffIndex);
  const removedRuns = effectiveRuns.slice(cutoffIndex);
  const removeRunIds = removedRuns.map((turn) => turn.run.id);
  const nativeId = await nativeSessionId({ account, workspaceId, conversationId });

  const restoredFiles: string[] = [];
  const revertedArtifacts: string[] = [];
  let skippedFiles = 0;
  const failedItems: string[] = [];
  let engineAlreadyRolledBack = false;

  // Step 1: Revert files & artifacts newest-first when requested.
  if (revertFiles && hasTauriInternals()) {
    const statuses = await turnUndoStatus(nativeId).catch(() => [] as TurnUndoStatusItem[]);
    const statusByRun = new Map(statuses.map((item) => [item.runId, item]));
    const newestFirst = [...removedRuns].reverse();

    for (const turn of newestFirst) {
      const status = statusByRun.get(turn.run.id);
      if (!status || status.revertedAtMs != null) continue;
      if (status.fileCount === 0 && status.artifactCount === 0) continue;

      const isTargetTurn = turn.run.id === targetRunId;
      try {
        const result = await turnUndoApply(nativeId, turn.run.id, {
          revertArtifacts: revertArtifacts && status.artifactCount > 0,
          rollbackEngine: isTargetTurn,
        });
        recordTurnUndone(result);
        for (const file of result.restoredFiles) {
          if (!restoredFiles.includes(file)) restoredFiles.push(file);
        }
        for (const artifact of result.revertedArtifacts) {
          if (!revertedArtifacts.includes(artifact)) revertedArtifacts.push(artifact);
        }
        skippedFiles += result.skippedFiles.length;
        for (const failure of [...result.failedFiles, ...result.failedArtifacts]) {
          failedItems.push(`${failure.path}: ${failure.reason}`);
        }
        if (isTargetTurn && result.engineRolledBack) {
          engineAlreadyRolledBack = true;
        }
      } catch (cause) {
        if (!isHarmlessNothingToUndo(cause)) {
          throw new Error(failureText(cause));
        }
      }
    }
  }

  // Step 2: Persist truncation in SQLite and roll back / reset native engine context.
  let engineRolledBack = engineAlreadyRolledBack;
  let engineReset = false;
  if (hasTauriInternals()) {
    const dbAccount = account || "local";
    const truncated = await invoke<ConversationTruncateResult>("conversation_turns_truncate", {
      account: dbAccount,
      conversation: conversationId,
      nativeConversationId: nativeId,
      fromRunId: targetRunId,
      removeRunIds,
      rollbackEngine: !engineAlreadyRolledBack,
    });
    engineRolledBack = engineAlreadyRolledBack || truncated.engineRolledBack;
    engineReset = truncated.engineReset;
  }

  // Step 3: Truncate in-memory Zustand stores & stream caches cleanly.
  for (const runId of removeRunIds) {
    runStreamedLength.delete(runId);
  }
  useTurnItemsStore.setState((state) => {
    let changed = false;
    const nextByRun = { ...state.byRun };
    for (const runId of removeRunIds) {
      if (runId in nextByRun) {
        delete nextByRun[runId];
        changed = true;
      }
    }
    return changed ? { byRun: nextByRun } : state;
  });

  useWorkspaceStructuredSessionStore.setState((state) => {
    const existing = state.sessions[conversationId];
    if (!existing) return state;
    const activeRemoved = Boolean(
      existing.activeRunId && removeRunIds.includes(existing.activeRunId),
    );
    return {
      sessions: {
        ...state.sessions,
        [conversationId]: {
          ...existing,
          runs: keptRuns,
          activeRunId: activeRemoved ? null : existing.activeRunId,
          activeTurnSettings: activeRemoved ? null : existing.activeTurnSettings,
          error: null,
        },
      },
    };
  });

  if (hasTauriInternals()) {
    void refreshTurnUndoStatus(nativeId);
  }
  if (folder && restoredFiles.length > 0) {
    checkoutChanged(folder);
    checkoutFilesChanged(folder);
  }

  return {
    targetRunId,
    removedCount: removedRuns.length,
    remainingCount: keptRuns.length,
    restoredFiles,
    revertedArtifacts,
    skippedFiles,
    failedItems,
    engineRolledBack,
    engineReset,
  };
}

function summarizeRevertNotice(
  verb: "edited" | "deleted",
  outcome: TruncateConversationOutcome,
): { tone?: "error"; message: string } | null {
  const parts: string[] = [];
  if (outcome.restoredFiles.length) {
    parts.push(
      outcome.restoredFiles.length === 1
        ? "restored 1 file"
        : `restored ${outcome.restoredFiles.length} files`,
    );
  }
  if (outcome.revertedArtifacts.length) {
    parts.push(
      outcome.revertedArtifacts.length === 1
        ? "reverted 1 artifact"
        : `reverted ${outcome.revertedArtifacts.length} artifacts`,
    );
  }
  if (outcome.failedItems.length) {
    const sample = outcome.failedItems.slice(0, 2).join("; ");
    return {
      tone: "error",
      message: `Conversation updated, but ${outcome.failedItems.length} file restore(s) failed (${sample}).`,
    };
  }
  if (verb === "deleted") {
    const removedLabel =
      outcome.removedCount === 1 ? "Removed 1 turn" : `Removed ${outcome.removedCount} turns`;
    return {
      message: parts.length ? `${removedLabel} and ${parts.join(", ")}.` : `${removedLabel}.`,
    };
  }
  if (parts.length) {
    return {
      message: `Resent edited message (${parts.join(", ")}).`,
    };
  }
  return null;
}

/**
 * CHAT-20: Truncates from `message` onward (reversing file changes if checked), persists to SQLite,
 * rolls back engine context, and sends `nextText` immediately so the conversation branches cleanly.
 */
export async function editAndResendTurn(
  params: TruncateConversationParams & {
    nextText: string;
    sendPrompt(text: string): Promise<void>;
  },
): Promise<TruncateConversationOutcome> {
  const trimmed = params.nextText.trim();
  if (!trimmed) {
    throw new Error("Write a message before resending.");
  }
  const outcome = await truncateConversationFromMessage(params);
  const notice = summarizeRevertNotice("edited", outcome);
  if (notice) notify(notice);
  await params.sendPrompt(trimmed);
  return outcome;
}

/**
 * CHAT-21: Deletes `message`'s turn and all later turns (optionally reverting files changed in
 * deleted turns), rolls back engine context, and persists the truncated conversation.
 */
export async function deleteTurnAndLater(
  params: TruncateConversationParams,
): Promise<TruncateConversationOutcome> {
  const outcome = await truncateConversationFromMessage(params);
  const notice = summarizeRevertNotice("deleted", outcome);
  if (notice) notify(notice);
  return outcome;
}
