import { useMemo, useState } from "react";
import { AlertTriangle, GitBranch } from "lucide-react";
import {
  Badge,
  Button,
  DiffView,
  FieldError,
  Surface,
  Text,
  diffFilesFromPatch,
  notify,
} from "@misty/ui";
import {
  commandLockWarning,
  isProtectedBranch,
  plainBranch,
  testResultOf,
} from "@misty/work/bots/bot_code_review";
import type { BotJobRecord } from "@misty/work/bots/bot_job_types";
import { errorText } from "@/shared/lib/format";

export function BotCodeReviewCard({
  job,
  branch,
  patch,
  onPushBranch,
  onOpenDraftPr,
}: {
  job: BotJobRecord;
  branch: string;
  patch: string;
  onPushBranch?: (branch: string) => Promise<void>;
  onOpenDraftPr?: (branch: string) => Promise<void>;
}) {
  const [busyAction, setBusyAction] = useState<"push" | "pr" | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);

  const files = useMemo(() => diffFilesFromPatch(patch), [patch]);

  const testBadge = useMemo(() => testResultOf(job), [job]);
  const lockWarning = useMemo(() => commandLockWarning(job), [job]);

  const normalizedBranch = plainBranch(branch);
  const isProtected = isProtectedBranch(normalizedBranch);

  async function runPush() {
    if (isProtected) {
      setActionError("Bots never push directly to main or master. Use a feature branch.");
      return;
    }
    if (!onPushBranch) return;
    setBusyAction("push");
    setActionError(null);
    try {
      await onPushBranch(normalizedBranch);
      notify({ message: `Pushed branch ${normalizedBranch}.` });
    } catch (err) {
      const msg = errorText(err);
      setActionError(msg);
      notify({ tone: "error", message: msg });
    } finally {
      setBusyAction(null);
    }
  }

  async function runDraftPr() {
    if (isProtected) {
      setActionError("Open a draft PR from a feature branch, never from main or master.");
      return;
    }
    if (!onOpenDraftPr) return;
    setBusyAction("pr");
    setActionError(null);
    try {
      await onOpenDraftPr(normalizedBranch);
      notify({ message: `Opened draft PR for ${normalizedBranch}.` });
    } catch (err) {
      const msg = errorText(err);
      setActionError(msg);
      notify({ tone: "error", message: msg });
    } finally {
      setBusyAction(null);
    }
  }

  return (
    <Surface
      tone="card"
      edge="hairline"
      radius="xl"
      data-testid={`bot-code-review-${job.id}`}
      className="flex flex-col gap-3 p-4"
    >
      <div className="flex items-center justify-between gap-3">
        <div className="flex min-w-0 items-center gap-2">
          <GitBranch aria-hidden="true" />
          <Text size="control" weight="semibold" tone="bright">
            {normalizedBranch || "Feature branch"}
          </Text>
        </div>
        <Badge tone={testBadge.tone} variant={testBadge.tone ? undefined : "outline"}>
          {testBadge.label}
        </Badge>
      </div>

      {lockWarning ? (
        <Surface
          tone="faint"
          edge="hairline"
          state="waiting"
          radius="lg"
          data-testid="bot-code-lock-warning"
          className="flex items-start gap-2 p-2.5"
        >
          <AlertTriangle aria-hidden="true" />
          <Text size="meta" tone="waiting" wrap>
            {lockWarning}
          </Text>
        </Surface>
      ) : null}

      {files.length > 0 ? (
        <div className="flex flex-col gap-2">
          {files.map((file) => (
            <DiffView key={file.path} input={{ patch, path: file.path }} />
          ))}
        </div>
      ) : (
        <Text size="meta" tone="muted">
          No diff changes recorded.
        </Text>
      )}

      {actionError ? <FieldError message={actionError} /> : null}

      <div className="flex items-center justify-between gap-2 pt-1">
        <Text size="caption" tone="muted">
          Bots push feature branches and open draft PRs only; merging is always up to you.
        </Text>
        <div className="flex shrink-0 items-center gap-2">
          {onPushBranch ? (
            <Button
              size="sm"
              variant="secondary"
              disabled={busyAction !== null || isProtected}
              onClick={() => void runPush()}
            >
              Push branch
            </Button>
          ) : null}
          {onOpenDraftPr ? (
            <Button
              size="sm"
              variant="primary"
              disabled={busyAction !== null || isProtected}
              onClick={() => void runDraftPr()}
            >
              Open draft PR
            </Button>
          ) : null}
        </div>
      </div>
    </Surface>
  );
}
