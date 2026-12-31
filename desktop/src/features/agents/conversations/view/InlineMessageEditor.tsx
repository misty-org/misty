import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import {
  Button,
  Checkbox,
  FieldError,
  PaneLoading,
  Surface,
  Text,
  Textarea,
} from "@misty-ui/desktop";
import type { TurnTruncatePreview } from "./AgentMessageActions";

export interface InlineMessageEditorProps {
  initialText: string;
  impact: TurnTruncatePreview | null;
  onCancel(): void;
  onSubmit(
    nextText: string,
    options: { revertFiles: boolean; revertArtifacts: boolean },
  ): Promise<void>;
}

/**
 * In-place editor shown directly inside a user message bubble for CHAT-20 (Edit an earlier
 * message), with optional snapshot file/artifact revert and Cancel / Save & resend actions.
 */
export function InlineMessageEditor({
  initialText,
  impact,
  onCancel,
  onSubmit,
}: InlineMessageEditorProps) {
  const [draftBody, setDraftBody] = useState(initialText);
  const [revertFiles, setRevertFiles] = useState(false);
  const [revertArtifacts, setRevertArtifacts] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);

  useEffect(() => {
    requestAnimationFrame(() => {
      const node = textareaRef.current;
      if (!node) return;
      node.focus();
      const end = node.value.length;
      node.setSelectionRange(end, end);
    });
  }, []);

  const fileCount = impact?.changedFileCount ?? 0;
  const artifactCount = impact?.changedArtifactCount ?? 0;
  const laterTurns = impact?.laterTurnCount ?? 0;
  const impactLine =
    laterTurns > 0
      ? `Replaces this message and removes ${laterTurns === 1 ? "1 later turn" : `${laterTurns} later turns`}.`
      : "Replaces this message and its reply.";

  const confirm = async () => {
    const trimmed = draftBody.trim();
    if (!trimmed || saving) return;
    setSaving(true);
    setError("");
    try {
      await onSubmit(trimmed, {
        revertFiles: Boolean(impact?.hasSnapshots && revertFiles),
        revertArtifacts: Boolean(
          impact?.hasSnapshots && revertFiles && artifactCount > 0 && revertArtifacts,
        ),
      });
    } catch (cause) {
      const detail =
        cause instanceof Error && cause.message
          ? cause.message
          : typeof cause === "string" && cause.trim()
            ? cause.trim()
            : "Couldn’t resend this message.";
      setError(detail);
      setSaving(false);
    }
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key === "Escape") {
      event.preventDefault();
      if (!saving) onCancel();
    } else if ((event.metaKey || event.ctrlKey) && event.key === "Enter") {
      event.preventDefault();
      void confirm();
    }
  };

  return (
    <Surface tone="card" edge="field" radius="lg" className="grid gap-2.5 p-3">
      <Textarea
        ref={textareaRef}
        variant="quiet"
        value={draftBody}
        disabled={saving}
        onChange={(event) => {
          setDraftBody(event.target.value);
          if (error) setError("");
        }}
        onKeyDown={handleKeyDown}
        aria-label="Edit message"
      />
      <Text as="p" bare size="meta" tone="muted" wrap className="m-0">
        {impactLine}
      </Text>
      {impact?.hasSnapshots ? (
        <div className="flex min-w-0 flex-col gap-1.5">
          <label className="flex items-center gap-2">
            <Checkbox
              checked={revertFiles}
              disabled={saving}
              onCheckedChange={(checked) => setRevertFiles(Boolean(checked))}
            />
            <Text as="span" bare size="meta" tone="default" wrap>
              {fileCount > 0
                ? `Also revert files changed in this and later turns (${fileCount === 1 ? "1 file" : `${fileCount} files`})`
                : `Also revert ${artifactCount === 1 ? "1 artifact" : `${artifactCount} artifacts`} changed in this and later turns`}
            </Text>
          </label>
          {revertFiles && fileCount > 0 && artifactCount > 0 ? (
            <label className="flex items-center gap-2 pl-6">
              <Checkbox
                checked={revertArtifacts}
                disabled={saving}
                onCheckedChange={(checked) => setRevertArtifacts(Boolean(checked))}
              />
              <Text as="span" bare size="meta" tone="default" wrap>
                {artifactCount === 1
                  ? "Also revert 1 artifact"
                  : `Also revert ${artifactCount} artifacts`}
              </Text>
            </label>
          ) : null}
        </div>
      ) : null}
      {error ? <FieldError message={error} /> : null}
      {saving ? <PaneLoading inline label="Updating conversation" /> : null}
      <div className="flex items-center justify-end gap-2">
        <Button variant="quiet" disabled={saving} onClick={onCancel}>
          Cancel
        </Button>
        <Button
          variant="primary"
          disabled={saving || !draftBody.trim()}
          onClick={() => void confirm()}
        >
          Save & resend
        </Button>
      </div>
    </Surface>
  );
}
