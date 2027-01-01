import type { ReactNode } from "react";
import { Upload } from "lucide-react";
import { Button, IconButton, OverflowFadeText, Text, Textarea } from "@misty-ui/desktop";
import type { commitChoice } from "@misty/core/git/workingTree";

/** The commit message under the changed files, with what stands in the way of committing. */
export function CommitBox({
  commit,
  message,
  onMessage,
  busy,
  canCommit,
  onCommit,
  onShowConflicts,
  draft,
}: {
  commit: ReturnType<typeof commitChoice>;
  message: string;
  onMessage(message: string): void;
  busy: boolean;
  canCommit: boolean;
  onCommit(push: boolean): void;
  /** Given while there are conflicts the list doesn't show. */
  onShowConflicts?(): void;
  draft: ReactNode;
}) {
  return (
    <div className="flex shrink-0 flex-col gap-2 border-t p-3">
      {commit.problem && (
        <Text size="meta" tone={commit.conflicts ? "changed" : "muted"} wrap>
          {commit.problem}
        </Text>
      )}
      {onShowConflicts && (
        <Button variant="quiet" className="self-center" onClick={onShowConflicts}>
          Show all conflicts
        </Button>
      )}
      <Textarea
        rows={2}
        aria-label="Commit message"
        placeholder="Commit message…"
        className="resize-none"
        value={message}
        disabled={busy}
        onChange={(event) => onMessage(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
            event.preventDefault();
            onCommit(false);
          }
        }}
      />
      <div className="flex min-w-0 items-center justify-end gap-1.5">
        <Button variant="secondary" shrink disabled={!canCommit} onClick={() => onCommit(false)}>
          <OverflowFadeText full>{commit.label}</OverflowFadeText>
        </Button>
        {draft}
        <IconButton
          label={commit.pushLabel}
          variant="primary"
          disabled={!canCommit}
          onClick={() => onCommit(true)}
        >
          <Upload />
        </IconButton>
      </div>
    </div>
  );
}
