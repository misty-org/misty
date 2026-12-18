import { Trash2 } from "lucide-react";
import { Button, Checkbox, IconButton, OverflowFadeText, Text, type PRLineDraft } from "@misty/ui";

export function GitLabBatchReviewBar({
  batchMode,
  onBatchModeChange,
  pending,
  submitting,
  onRemove,
  onClear,
  onSubmit,
}: {
  batchMode: boolean;
  onBatchModeChange(next: boolean): void;
  pending: readonly PRLineDraft[];
  submitting: boolean;
  onRemove(index: number): void;
  onClear(): void;
  onSubmit(): void;
}) {
  return (
    <div className="flex flex-col gap-1.5 border-b border-edge bg-surface-subtle/40 px-3 py-2">
      <div className="flex items-center justify-between gap-2">
        <label className="flex items-center gap-1.5">
          <Checkbox
            checked={batchMode}
            disabled={submitting}
            onCheckedChange={(checked) => onBatchModeChange(Boolean(checked))}
          />
          <Text size="meta">Batch review</Text>
        </label>
        {pending.length > 0 && (
          <div className="flex items-center gap-1.5">
            <Button
              type="button"
              size="sm"
              variant="quiet"
              disabled={submitting}
              onClick={onClear}
            >
              Clear
            </Button>
            <Button
              type="button"
              size="sm"
              variant="primary"
              disabled={submitting}
              onClick={onSubmit}
            >
              {`Submit review (${pending.length})`}
            </Button>
          </div>
        )}
      </div>
      {pending.map((draft, index) => (
        <div
          key={`${draft.path}:${draft.line}:${index}`}
          className="flex items-center justify-between gap-2"
        >
          <OverflowFadeText className="text-caption">
            {`${draft.path}:${draft.line} — ${draft.body}`}
          </OverflowFadeText>
          <IconButton
            label={`Remove staged comment ${index + 1}`}
            disabled={submitting}
            onClick={() => onRemove(index)}
          >
            <Trash2 />
          </IconButton>
        </div>
      ))}
    </div>
  );
}
