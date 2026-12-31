import { useId, useState } from "react";
import { GripVertical, Trash2 } from "lucide-react";
import {
  Button,
  Checkbox,
  CommitPushNotice,
  IconButton,
  Input,
  OverflowFadeText,
  Text,
  notify,
  usePointerReorder,
} from "@misty-ui/desktop";
import { committedBeforePushFailed } from "@misty/work/git/workingTree";
import { checkoutChanged } from "@/shared/lib/checkoutUpdates";
import { repositoryForgeAPI } from "@/features/agents/context-panel/repositoryForgeApi";
import {
  clearCommitQueue,
  enqueueCommit,
  removeQueuedCommit,
  reorderQueuedCommit,
  runCommitQueue,
  useCommitQueue,
} from "@/features/agents/context-panel/commitQueue";

export function ChatCommitControls({
  repoRoot,
  canWrite,
  visible = true,
  scope = "default",
}: {
  repoRoot: string;
  canWrite: boolean;
  visible?: boolean;
  scope?: string;
}) {
  const [commitMessage, setCommitMessage] = useState("");
  const [signed, setSigned] = useState(false);
  const [committing, setCommitting] = useState(false);
  const [pushError, setPushError] = useState<string>();
  const queue = useCommitQueue(scope, repoRoot);
  const queueReorderScope = useId();
  const moveQueued = (id: string, targetId: string, after: boolean) => {
    const from = queue.findIndex((item) => item.id === id);
    const targetIndex = queue.findIndex((item) => item.id === targetId);
    if (from < 0 || targetIndex < 0 || from === targetIndex) return;
    let to = after ? targetIndex + 1 : targetIndex;
    if (from < to) to -= 1;
    if (from !== to) reorderQueuedCommit(scope, repoRoot, from, to);
  };
  const queueReorder = usePointerReorder<HTMLDivElement>({
    scope: queueReorderScope,
    axis: "y",
    getDrag: (id) => {
      const item = queue.find((entry) => entry.id === id);
      return item ? { id, label: item.message } : null;
    },
    onDrop: (drag, target, after) => {
      if (canWrite && !committing) moveQueued(drag.id, target, after);
    },
    onKeyboardMove: (id, direction) => {
      if (!canWrite || committing) return;
      const from = queue.findIndex((item) => item.id === id);
      const to = from + direction;
      if (from >= 0 && to >= 0 && to < queue.length) {
        reorderQueuedCommit(scope, repoRoot, from, to);
      }
    },
  });

  const submit = async (push: boolean, retry = false) => {
    if (!visible || !repoRoot || committing || (!retry && (!canWrite || !commitMessage.trim())))
      return;
    setCommitting(true);
    try {
      if (retry) {
        await repositoryForgeAPI.push(repoRoot);
      } else {
        if (signed) {
          await repositoryForgeAPI.commitAndPush(repoRoot, commitMessage, push, undefined, true);
        } else {
          await repositoryForgeAPI.commitAndPush(repoRoot, commitMessage, push);
        }
        setCommitMessage("");
      }
      if (push) setPushError(undefined);
      notify({
        message: retry ? "Pushed branch." : push ? "Committed and pushed." : "Committed changes.",
      });
    } catch (cause) {
      const detail = committedBeforePushFailed(cause);
      if (detail) {
        setPushError(detail);
        setCommitMessage("");
      } else {
        const message =
          cause instanceof Error ? cause.message : typeof cause === "string" ? cause : "";
        if (retry) setPushError(message || "Push failed.");
        else notify({ message: message || "Commit failed.", tone: "error" });
      }
    } finally {
      checkoutChanged(repoRoot);
      setCommitting(false);
    }
  };

  const handleQueue = () => {
    if (!canWrite || !repoRoot || !commitMessage.trim() || committing) return;
    try {
      enqueueCommit(scope, repoRoot, {
        message: commitMessage.trim(),
        signed,
        pushAfter: false,
      });
      setCommitMessage("");
      notify({ message: "Added commit to queue." });
    } catch (cause) {
      notify({
        tone: "error",
        message: cause instanceof Error ? cause.message : "Could not queue commit.",
      });
    }
  };

  const handleRunQueue = async () => {
    if (!canWrite || !repoRoot || committing || queue.length === 0) return;
    setCommitting(true);
    try {
      const result = await runCommitQueue(scope, repoRoot);
      if (result.failedId) {
        notify({ tone: "error", message: result.error || "Queued commit failed." });
      } else if (result.committedIds.length > 0) {
        notify({
          message: `Ran ${result.committedIds.length} queued ${
            result.committedIds.length === 1 ? "commit" : "commits"
          }.`,
        });
      }
    } finally {
      setCommitting(false);
    }
  };

  if (!visible) return null;
  return (
    <>
      {pushError && (
        <CommitPushNotice
          detail={pushError}
          busy={committing}
          onPush={() => void submit(true, true)}
          onDismiss={() => setPushError(undefined)}
        />
      )}
      {canWrite && (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            void submit(false);
          }}
          className="flex items-center gap-2 border-b border-edge px-3 py-2"
        >
          <Input
            disabled={committing}
            value={commitMessage}
            onChange={(event) => setCommitMessage(event.target.value)}
            placeholder="Commit message…"
            aria-label="Commit message"
            className="flex-1"
          />
          <label className="flex items-center gap-1.5">
            <Checkbox
              checked={signed}
              disabled={committing}
              onCheckedChange={(value) => setSigned(Boolean(value))}
            />
            <Text size="meta" tone="muted">
              Sign
            </Text>
          </label>
          <Button type="submit" size="sm" disabled={committing || !commitMessage.trim()}>
            Commit
          </Button>
          <Button
            type="button"
            size="sm"
            variant="quiet"
            disabled={committing || !commitMessage.trim()}
            onClick={() => void submit(true)}
          >
            Commit &amp; push
          </Button>
          <Button
            type="button"
            size="sm"
            variant="secondary"
            disabled={committing || !commitMessage.trim()}
            onClick={handleQueue}
          >
            Queue commit
          </Button>
        </form>
      )}
      {queue.length > 0 && (
        <div className="flex flex-col gap-1.5 border-b border-edge bg-surface-subtle/40 px-3 py-2">
          <div className="flex items-center justify-between gap-2">
            <Text size="meta" weight="medium">
              {`Queued commits (${queue.length})`}
            </Text>
            <div className="flex items-center gap-1.5">
              {canWrite && (
                <Button
                  type="button"
                  size="sm"
                  variant="primary"
                  disabled={committing}
                  onClick={() => void handleRunQueue()}
                >
                  Run queue
                </Button>
              )}
              {canWrite && (
                <Button
                  type="button"
                  size="sm"
                  variant="quiet"
                  disabled={committing}
                  onClick={() => clearCommitQueue(scope, repoRoot)}
                >
                  Clear
                </Button>
              )}
            </div>
          </div>
          <div {...(canWrite && !committing ? queueReorder : {})} className="flex flex-col gap-0.5">
            {queue.map((item) => (
              <div
                key={item.id}
                data-reorder-item={canWrite && !committing ? item.id : undefined}
                className="flex flex-col gap-0.5"
              >
                <div
                  data-reorder-handle={canWrite && !committing ? "" : undefined}
                  data-reorder-preview={canWrite && !committing ? "" : undefined}
                  className="flex items-center justify-between gap-2"
                >
                  <div className="flex min-w-0 flex-1 items-center gap-1.5">
                    {canWrite ? (
                      <Text
                        bare
                        tone="muted"
                        className="flex shrink-0 cursor-grab opacity-60 active:cursor-grabbing"
                      >
                        <GripVertical aria-hidden className="size-(--ui-icon-detail)" />
                      </Text>
                    ) : null}
                    <OverflowFadeText className="text-caption">{item.message}</OverflowFadeText>
                  </div>
                  {canWrite && (
                    <div className="flex items-center gap-1" data-reorder-ignore="">
                      <IconButton
                        label="Remove queued commit"
                        disabled={committing}
                        onClick={() => removeQueuedCommit(scope, repoRoot, item.id)}
                      >
                        <Trash2 />
                      </IconButton>
                    </div>
                  )}
                </div>
                {item.error && (
                  <Text size="meta" tone="danger">
                    {item.error}
                  </Text>
                )}
              </div>
            ))}
          </div>
        </div>
      )}
    </>
  );
}
