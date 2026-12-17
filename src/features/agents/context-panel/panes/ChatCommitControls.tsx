import { useState } from "react";
import { Button, CommitPushNotice, Input, notify } from "@misty/ui";
import { checkoutChanged, committedBeforePushFailed } from "@/shared/lib/checkout_updates";
import { repositoryForgeAPI } from "@/features/agents/context-panel/repository_forge_api";

export function ChatCommitControls({
  repoRoot,
  canWrite,
  visible = true,
}: {
  repoRoot: string;
  canWrite: boolean;
  visible?: boolean;
}) {
  const [commitMessage, setCommitMessage] = useState("");
  const [committing, setCommitting] = useState(false);
  const [pushError, setPushError] = useState<string>();

  const submit = async (push: boolean, retry = false) => {
    if (!visible || !repoRoot || committing || (!retry && (!canWrite || !commitMessage.trim())))
      return;
    setCommitting(true);
    try {
      if (retry) {
        await repositoryForgeAPI.push(repoRoot);
      } else {
        // Keep T3's staged-first commit behavior for existing chat changes.
        await repositoryForgeAPI.commitAndPush(repoRoot, commitMessage, push);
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
        </form>
      )}
    </>
  );
}
