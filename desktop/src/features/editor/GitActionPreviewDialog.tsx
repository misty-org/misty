import { useEffect, useState } from "react";
import { AlertTriangle, ShieldCheck } from "lucide-react";
import {
  Button,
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
import type {
  ProjectAccessClient,
  ProjectGitActionPreview,
  ProjectGitPreviewRequest,
} from "./project_access";

/**
 * Preview & confirmation dialog shown before every Git action that changes history.
 * Explains what will happen, lists affected commits and warnings, and confirms that Misty saves
 * a recovery point so Undo works afterwards.
 */
export function GitActionPreviewDialog({
  open,
  access,
  request,
  confirmLabel,
  danger = false,
  busy = false,
  onClose,
  onConfirm,
}: {
  open: boolean;
  access: ProjectAccessClient;
  request: ProjectGitPreviewRequest | null;
  confirmLabel: string;
  danger?: boolean;
  busy?: boolean;
  onClose(): void;
  onConfirm(): void;
}) {
  const [preview, setPreview] = useState<ProjectGitActionPreview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    if (!open || !request) {
      setPreview(null);
      setError(null);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setError(null);
    void access
      .gitPreviewAction(request)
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
  }, [access, open, request]);

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{preview?.title ?? confirmLabel}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {loading ? (
            <PaneLoading inline label="Checking what will change" />
          ) : error ? (
            <ErrorState title="Couldn’t preview this action" line={error} />
          ) : preview ? (
            <div className="flex flex-col gap-3">
              <Text size="body" wrap>
                {preview.summary}
              </Text>
              {preview.warnings.length > 0 ? (
                <Surface tone="well" edge="hairline" radius="lg" className="flex flex-col gap-2 p-3">
                  {preview.warnings.map((warning, index) => (
                    <div key={index} className="flex items-start gap-2">
                      <AlertTriangle aria-hidden="true" className="mt-0.5 shrink-0 text-tone-amber" />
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
                    Commits involved ({preview.affectedCommits.length})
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
              {preview.createsRecoveryPoint ? (
                <div className="flex items-start gap-2">
                  <ShieldCheck aria-hidden="true" className="mt-0.5 shrink-0 text-tone-green" />
                  <Text size="meta" tone="muted" wrap>
                    Misty saves a recovery point before running this, so Undo can restore your
                    previous state afterwards.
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
            variant={danger ? "danger" : "primary"}
            disabled={loading || Boolean(error) || busy}
            onClick={onConfirm}
          >
            {confirmLabel}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
