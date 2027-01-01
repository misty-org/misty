import { useEffect, useState } from "react";
import {
  Badge,
  Checkbox,
  ConfirmDeleteDialog,
  FieldError,
  OverflowFadeText,
  PaneLoading,
  RowGroup,
  Text,
  Tooltip,
  notify,
} from "@misty-ui/desktop";
import {
  turnUndoApply,
  type TurnUndoFilePreview,
  type TurnUndoPreview,
  type TurnUndoResult,
} from "@api/native/turnUndo";
import { engineDisplayName } from "@features/agents/personal/engineDisplayName";
import { recordTurnUndone } from "./turnUndoStore";

export interface TurnUndoDialogProps {
  open: boolean;
  onOpenChange(open: boolean): void;
  conversationId: string;
  runId: string;
  preview: TurnUndoPreview | null;
  loading: boolean;
  loadError: string;
  onCompleted?(result: TurnUndoResult): void;
}

function actionBadge(file: TurnUndoFilePreview): {
  label: string;
  tone?: "green" | "red" | "amber";
} {
  if (file.status === "skipped") return { label: "Skipped", tone: "amber" };
  if (file.action === "delete") return { label: "Delete", tone: "red" };
  if (file.action === "recreate") return { label: "Recreate", tone: "green" };
  return { label: "Restore" };
}

function summarizeResult(result: TurnUndoResult): { tone?: "error"; message: string } {
  const parts: string[] = [];
  if (result.restoredFiles.length) {
    parts.push(
      result.restoredFiles.length === 1
        ? "Restored 1 file"
        : `Restored ${result.restoredFiles.length} files`,
    );
  }
  if (result.revertedArtifacts.length) {
    parts.push(
      result.revertedArtifacts.length === 1
        ? "reverted 1 artifact"
        : `reverted ${result.revertedArtifacts.length} artifacts`,
    );
  }
  if (result.engineRolledBack) {
    parts.push("rolled back engine context");
  }
  if (result.skippedFiles.length) {
    parts.push(`${result.skippedFiles.length} skipped`);
  }
  const failures = [...result.failedFiles, ...result.failedArtifacts];
  if (failures.length) {
    const sample = failures
      .slice(0, 2)
      .map((item) => `${item.path}: ${item.reason}`)
      .join("; ");
    parts.push(`${failures.length} failed (${sample})`);
    return { tone: "error", message: `${parts.join(", ")}.` };
  }
  if (result.engineRollbackNote) {
    parts.push(`context rollback skipped: ${result.engineRollbackNote}`);
  }
  return {
    message: parts.length ? `${parts.join(", ")}.` : "Turn changes restored.",
  };
}

function summaryLine(preview: TurnUndoPreview | null, loading: boolean, loadError: string): string {
  if (loading) return "Checking which files and artifacts changed during this turn.";
  if (loadError) return "Couldn't inspect this turn's snapshot.";
  if (!preview) return "Restore files changed during this turn.";
  if (preview.blockedReason) return preview.blockedReason;
  const readyCount = preview.files.filter((file) => file.status === "ready").length;
  const hasLater = preview.files.some((file) => file.status === "ready" && file.laterTurnsAffected);
  const base =
    readyCount === 1
      ? "Restore 1 file to how it was before this turn."
      : readyCount > 1
        ? `Restore ${readyCount} files to how they were before this turn.`
        : preview.artifacts.length
          ? "Revert the artifacts saved during this turn."
          : "Roll back this turn's context.";
  return hasLater
    ? `${base} Later changes made to those files will also be reverted.`
    : `${base} Conversation messages stay as they are.`;
}

export function TurnUndoDialog({
  open,
  onOpenChange,
  conversationId,
  runId,
  preview,
  loading,
  loadError,
  onCompleted,
}: TurnUndoDialogProps) {
  const [revertArtifacts, setRevertArtifacts] = useState(true);
  const [rollbackEngine, setRollbackEngine] = useState(true);

  useEffect(() => {
    if (open) {
      setRevertArtifacts(true);
      setRollbackEngine(true);
    }
  }, [open, runId]);

  const artifactCount = preview?.artifacts.length ?? 0;
  const engineLabel = preview?.engine ? engineDisplayName(preview.engine) : "the agent";

  const handleConfirm = async () => {
    const result = await turnUndoApply(conversationId, runId, {
      revertArtifacts: artifactCount > 0 ? revertArtifacts : false,
      rollbackEngine: preview?.canRollbackEngine ? rollbackEngine : false,
    });
    recordTurnUndone(result);
    const notice = summarizeResult(result);
    notify(notice);
    onCompleted?.(result);
  };

  return (
    <ConfirmDeleteDialog
      open={open}
      onOpenChange={onOpenChange}
      title="Undo this turn?"
      what={summaryLine(preview, loading, loadError)}
      confirmLabel="Restore"
      confirmDisabled={loading || Boolean(loadError) || !preview?.canUndo}
      onConfirm={handleConfirm}
    >
      {loading ? <PaneLoading inline label="Checking turn changes" /> : null}
      {loadError ? <FieldError message={loadError} /> : null}
      {!loading && !loadError && preview ? (
        <div className="flex min-w-0 flex-col gap-3">
          {preview.files.length > 0 ? (
            <div className="max-h-56 overflow-y-auto">
              <RowGroup>
                {preview.files.map((file) => {
                  const badge = actionBadge(file);
                  const badgeNode = <Badge tone={badge.tone}>{badge.label}</Badge>;
                  return (
                    <div
                      key={`${file.place}:${file.path}`}
                      className="flex min-w-0 items-center justify-between gap-2 px-2 py-1.5"
                    >
                      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                        <OverflowFadeText>
                          <Text as="span" bare size="meta" tone="default">
                            {file.relative}
                          </Text>
                        </OverflowFadeText>
                        {file.status === "ready" && file.laterTurnsAffected ? (
                          <Text as="span" bare size="caption" tone="muted" wrap>
                            Also reverts later edits to this file
                          </Text>
                        ) : file.status === "skipped" && file.reason ? (
                          <Text as="span" bare size="caption" tone="muted" wrap>
                            {file.reason}
                          </Text>
                        ) : null}
                      </div>
                      <div className="shrink-0">
                        {file.status === "skipped" && file.reason ? (
                          <Tooltip content={file.reason}>
                            <span>{badgeNode}</span>
                          </Tooltip>
                        ) : (
                          badgeNode
                        )}
                      </div>
                    </div>
                  );
                })}
              </RowGroup>
            </div>
          ) : null}

          {artifactCount > 0 ? (
            <label className="flex items-center gap-2">
              <Checkbox
                checked={revertArtifacts}
                onCheckedChange={(checked) => setRevertArtifacts(Boolean(checked))}
              />
              <Text as="span" bare size="meta" tone="default">
                {artifactCount === 1
                  ? "Also revert 1 artifact"
                  : `Also revert ${artifactCount} artifacts`}
              </Text>
            </label>
          ) : null}

          {preview.canRollbackEngine ? (
            <label className="flex items-center gap-2">
              <Checkbox
                checked={rollbackEngine}
                onCheckedChange={(checked) => setRollbackEngine(Boolean(checked))}
              />
              <Text as="span" bare size="meta" tone="default">
                Also roll back {engineLabel} context to before this turn
              </Text>
            </label>
          ) : null}
        </div>
      ) : null}
    </ConfirmDeleteDialog>
  );
}
