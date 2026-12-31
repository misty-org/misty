import { useCallback, useLayoutEffect, useState } from "react";
import { Quote, Send } from "lucide-react";
import { Button, notify } from "@misty-ui/desktop";
import { requestOpenRoute } from "@/shared/lib/openRoute";
import { workDraftPort } from "@/shared/lib/workDraftPort";
import { WorkDraftDialog } from "@/features/spaces/tasks/WorkDraftDialog";
import { readLastDraftTarget } from "@/features/spaces/tasks/workDraftPreference";
import type { ReviewDraftMode } from "./reviewDraftPrompts";

export interface ReviewDraftRequest {
  title: string;
  prompt: string;
  mode: ReviewDraftMode;
  notice?: string;
  checkOwner?(): void;
  beforeOpen?(): Promise<void>;
}

/**
 * Shared Send-to-agent and Quote state machine for PR items, diffs, and review artifacts.
 * Never calls `workDraftPort.targets()` on initial render; targets are resolved lazily on click.
 */
export function useReviewDraftController({
  spaceId,
  checkout,
  repoLabel,
  branch,
  onActive,
}: {
  spaceId?: string;
  checkout?: string;
  repoLabel?: string;
  branch?: string;
  onActive?(active: boolean): void;
}) {
  const [pending, setPending] = useState<ReviewDraftRequest>();
  const canDraft = Boolean(workDraftPort.maybe());

  useLayoutEffect(() => {
    if (!pending || !onActive) return;
    onActive(true);
    return () => onActive(false);
  }, [pending, onActive]);

  const start = useCallback(
    (request: ReviewDraftRequest) => {
      const port = workDraftPort.maybe();
      if (!port) {
        notify({ tone: "error", message: "No Build threads are available right now." });
        return;
      }
      try {
        request.checkOwner?.();
      } catch (cause) {
        notify({
          tone: "error",
          message:
            cause instanceof Error && cause.message
              ? cause.message
              : "Reopen this review before continuing.",
        });
        return;
      }

      // Quote appends directly to the last-used active thread without leaving the page when
      // a valid target is already remembered and no async pre-open check is required.
      if (request.mode === "quote" && port.append && !request.beforeOpen) {
        const rememberedId = readLastDraftTarget(spaceId);
        if (rememberedId) {
          const targets = port.targets();
          const match = targets.find((item) => item.id === rememberedId);
          if (match) {
            try {
              const resolved = port.append(match.id, request.prompt.trim());
              const route = port.route?.(
                typeof resolved === "string" && resolved ? resolved : match.id,
              );
              notify({
                message: `Added quote to ${match.name}.`,
                ...(route
                  ? { action: { label: "Open", onSelect: () => requestOpenRoute(route) } }
                  : {}),
              });
              return;
            } catch {
              // Remembered target may have been archived/closed; fall through to the picker dialog.
            }
          }
        }
      }

      setPending(request);
    },
    [spaceId],
  );

  const dialog = pending ? (
    <WorkDraftDialog
      title={pending.title}
      spaceId={spaceId ?? ""}
      checkout={checkout}
      repoLabel={repoLabel}
      branch={branch}
      mode={pending.mode}
      prompt={pending.prompt}
      notice={pending.notice}
      checkOwner={pending.checkOwner}
      beforeOpen={pending.beforeOpen}
      onClose={() => setPending(undefined)}
    />
  ) : null;

  return { canDraft, start, dialog };
}

/** Compact Quote + Send to agent buttons for PR comments, threads, descriptions, and diffs. */
export function ReviewDraftButtons({
  itemLabel,
  disabled,
  onQuote,
  onSend,
}: {
  itemLabel: string;
  disabled?: boolean;
  onQuote(): void;
  onSend(): void;
}) {
  return (
    <div className="flex shrink-0 items-center gap-1">
      <Button
        size="sm"
        variant="quiet"
        icon={Quote}
        disabled={disabled}
        aria-label={`Quote ${itemLabel}`}
        onClick={onQuote}
      >
        Quote
      </Button>
      <Button
        size="sm"
        variant="secondary"
        icon={Send}
        disabled={disabled}
        aria-label={`Send ${itemLabel} to agent`}
        onClick={onSend}
      >
        Send to agent
      </Button>
    </div>
  );
}
