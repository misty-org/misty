import { useState } from "react";
import { ArrowDown, ArrowUp, Trash2 } from "lucide-react";
import {
  Button,
  Checkbox,
  CommitPushNotice,
  IconButton,
  Input,
  OverflowFadeText,
  Text,
  notify,
} from "@misty/ui";
import { checkoutChanged, committedBeforePushFailed } from "@/shared/lib/checkout_updates";
import { repositoryForgeAPI } from "@/features/agents/context-panel/repository_forge_api";
import {
  clearCommitQueue,
  enqueueCommit,
  removeQueuedCommit,
  reorderQueuedCommit,
  runCommitQueue,
  useCommitQueue,
} from "@/features/agents/context-panel/commit_queue";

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

  const submit = async (push: boolean, retry = false) => {
    if (!visible || !repoRoot || committing || (!retry && (!canWrite || !commitMessage.trim())))
      return;
    setCommitting(true);
    try {
      if (retry) {
        await repositoryForgeAPI.push(repoRoot);
      } else {
        // Keep T3's staged-first commit behavior for existing chat changes.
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
          {queue.map((item, index) => (
            <div key={item.id} className="flex flex-col gap-0.5">
              <div className="flex items-center justify-between gap-2">
                <OverflowFadeText className="text-caption">{item.message}</OverflowFadeText>
                {canWrite && (
                  <div className="flex items-center gap-1">
                    <IconButton
                      label="Move queued commit up"
                      disabled={committing || index === 0}
                      onClick={() => reorderQueuedCommit(scope, repoRoot, index, index - 1)}
                    >
                      <ArrowUp />
                    </IconButton>
                    <IconButton
                      label="Move queued commit down"
                      disabled={committing || index === queue.length - 1}
                      onClick={() => reorderQueuedCommit(scope, repoRoot, index, index + 1)}
                    >
                      <ArrowDown />
                    </IconButton>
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
      )}
    </>
  );
}
