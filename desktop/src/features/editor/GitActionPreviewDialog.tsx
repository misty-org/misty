import { useEffect, useState } from "react";
import { AlertTriangle, ShieldCheck } from "lucide-react";
import {
  Button,
  Checkbox,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  ErrorState,
  PaneLoading,
  Surface,
  Text,
} from "@misty/ui";
import { gitActionWords, type GitActionRequest } from "@misty/work/project/git_actions";
import type {
  ProjectAccessClient,
  ProjectGitActionPreview,
  ProjectGitPreviewRequest,
} from "./project_access";

type MergeStyle = "auto" | "commit" | "squash";

/** Choices that change what the preview says. */
function GitActionOptions({
  preview,
  disabled,
  onChange,
}: {
  preview: ProjectGitPreviewRequest;
  disabled: boolean;
  onChange(preview: ProjectGitPreviewRequest): void;
}) {
  if (preview.kind === "merge") {
    return (
      <ChoiceGroup
        label="How to merge"
        size="sm"
        disabled={disabled}
        value={preview.squash ? "squash" : preview.noFf ? "commit" : "auto"}
        onChange={(value) => {
          const style = value as MergeStyle;
          onChange({ ...preview, noFf: style === "commit", squash: style === "squash" });
        }}
        options={[
          { value: "auto", label: "Fast-forward if possible" },
          { value: "commit", label: "Merge commit" },
          { value: "squash", label: "Squash" },
        ]}
      />
    );
  }
  if (preview.kind === "deleteBranch" || preview.kind === "worktreeRemove") {
    return (
      <label className="flex cursor-pointer items-center gap-2">
        <Checkbox
          checked={preview.force ?? false}
          disabled={disabled}
          onCheckedChange={(checked) => onChange({ ...preview, force: Boolean(checked) })}
        />
        <Text size="meta">
          {preview.kind === "deleteBranch"
            ? "Delete it even if its commits aren’t merged"
            : "Remove it even with uncommitted changes"}
        </Text>
      </label>
    );
  }
  return null;
}

/** Shows what a Git action will do before it runs. */
export function GitActionPreviewDialog({
  access,
  request,
  busy = false,
  onChange,
  onClose,
  onConfirm,
}: {
  access: ProjectAccessClient;
  request: GitActionRequest | null;
  busy?: boolean;
  onChange(request: GitActionRequest): void;
  onClose(): void;
  onConfirm(preview: ProjectGitActionPreview): void;
}) {
  const [preview, setPreview] = useState<ProjectGitActionPreview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    setError(null);
    if (!request) {
      setPreview(null);
      return;
    }
    let cancelled = false;
    setLoading(true);
    void access
      .gitPreviewAction(request.preview)
      .then((result) => {
        if (!cancelled) setPreview(result);
      })
      .catch((err: unknown) => {
        if (!cancelled) setError(err instanceof Error ? err.message : String(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [access, request]);

  const words = request ? gitActionWords(request.preview) : undefined;

  return (
    <Dialog open={Boolean(request)} onOpenChange={(next) => !next && !busy && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{preview?.title ?? words?.confirm}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {loading && !preview ? (
            <PaneLoading inline label="Checking what will change" />
          ) : error ? (
            <ErrorState title="Couldn’t preview this action" line={error} />
          ) : preview ? (
            <div className="flex flex-col gap-3">
              {preview.summary ? (
                <Text size="body" wrap>
                  {preview.summary}
                </Text>
              ) : null}
              {request ? (
                <GitActionOptions
                  preview={request.preview}
                  disabled={busy}
                  onChange={(next) => onChange({ ...request, preview: next })}
                />
              ) : null}
              {preview.blocked ? (
                <Text role="alert" size="control" tone="danger" wrap>
                  {preview.blocked}
                </Text>
              ) : null}
              {preview.warnings.length > 0 ? (
                <Surface
                  tone="well"
                  edge="hairline"
                  radius="lg"
                  className="flex flex-col gap-2 p-3"
                >
                  {preview.warnings.map((warning, index) => (
                    <div key={index} className="flex items-start gap-2">
                      <AlertTriangle
                        aria-hidden="true"
                        className="mt-0.5 shrink-0 text-tone-amber"
                      />
                      <Text size="meta" wrap>
                        {warning}
                      </Text>
                    </div>
                  ))}
                </Surface>
              ) : null}
              {preview.affectedCommits.length > 0 ? (
                <div className="flex flex-col gap-1">
                  <Text size="meta" tone="muted" weight="medium">
                    Commits ({preview.affectedCommits.length})
                  </Text>
                  <Surface
                    tone="well"
                    edge="hairline"
                    radius="lg"
                    className="misty-scrollbar flex max-h-40 flex-col gap-1 overflow-y-auto p-2"
                  >
                    {preview.affectedCommits.map((line, idx) => (
                      <Text key={idx} size="meta" tone="default" full>
                        {line}
                      </Text>
                    ))}
                  </Surface>
                </div>
              ) : null}
              {preview.createsRecoveryPoint && !preview.blocked ? (
                <div className="flex items-start gap-2">
                  <ShieldCheck aria-hidden="true" className="mt-0.5 shrink-0 text-tone-green" />
                  <Text size="meta" tone="muted" wrap>
                    You can undo this afterwards.
                  </Text>
                </div>
              ) : null}
            </div>
          ) : null}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose} disabled={busy}>
            Cancel
          </Button>
          <Button
            variant={words?.danger ? "danger" : "primary"}
            disabled={loading || !preview || Boolean(error || preview.blocked) || busy}
            onClick={() => preview && onConfirm(preview)}
          >
            {words?.confirm}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
