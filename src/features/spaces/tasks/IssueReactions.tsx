// T3 Code IssueDetailPanel and PullRequestReactions. MIT © 2026 T3 Tools Inc.
import { useLayoutEffect, useRef, useState } from "react";
import {
  CommentReactions,
  GithubCommentEditor,
  type GithubCommentChange,
  notify,
  type IssueReactionPage,
  type ItemFieldSource,
  type ReviewReactionAction,
} from "@misty/ui";
import type { ForgeIssue } from "@/features/agents/project_repository";

type Row = IssueReactionPage["rows"][number];
type Comment = NonNullable<ForgeIssue["comments"]>[number];

export function useIssueReactions(
  source: ItemFieldSource | undefined,
  issue: ForgeIssue,
  reload?: () => void,
) {
  const [page, setPage] = useState<{ key: string; rows: Row[] }>();
  const [busy, setBusy] = useState(false);
  const owner = useRef<object | null>(null);
  const writing = useRef(false);
  const key = source?.reactions ? JSON.stringify([source.key, issue.updatedAt]) : undefined;
  const [sequence, refresh] = useState(0);
  const latest = useRef(source);
  useLayoutEffect(() => {
    latest.current = source;
  });
  useLayoutEffect(() => {
    const active = latest.current;
    if (!key || !active?.reactions || !active.current()) return;
    const token = {};
    owner.current = token;
    const invalidate = () => {
      if (owner.current !== token) return;
      owner.current = null;
      writing.current = false;
      setPage(undefined);
      setBusy(false);
    };
    const detach = active.onInvalidate(invalidate);
    void active
      .reactions()
      .then((next) => {
        if (
          owner.current === token &&
          active.current() &&
          next.title === issue.title &&
          next.state.toLowerCase() === issue.state.toLowerCase()
        )
          setPage({ key, rows: next.rows });
      })
      .catch(() => {
        /* gh sign-in is optional for reading local issue data. */
      });
    return () => {
      detach();
      invalidate();
    };
  }, [key, sequence, issue.title, issue.state]);

  async function change(action: ReviewReactionAction | GithubCommentChange) {
    const token = owner.current;
    if (
      !source ||
      !token ||
      writing.current ||
      !source.current() ||
      latest.current?.key !== source.key
    )
      return false;
    writing.current = true;
    setBusy(true);
    try {
      if (action.kind === "reaction") {
        if (!source.react) return false;
        await source.react(action);
      } else {
        if (!source.changeComment) return false;
        await source.changeComment(action);
        if (owner.current === token && source.current()) reload?.();
      }
      return true;
    } catch {
      if (token === owner.current && source.current())
        notify({
          tone: "error",
          message: "Couldn’t confirm that change. Check the issue before trying again.",
        });
      return false;
    } finally {
      if (token === owner.current) {
        writing.current = false;
        setBusy(false);
        setPage(undefined);
        if (source.current()) refresh((n) => n + 1);
      }
    }
  }

  return (comment?: Comment) => {
    if (!key || !page || page.key !== key || !source?.current()) return null;
    const row = comment
      ? page.rows.find((item, i) => i > 0 && item.id === comment.id)
      : page.rows[0];
    const entry = comment ?? issue;
    if (!row || row.body !== (entry.body ?? "") || row.author !== (entry.author || "unknown"))
      return null;
    return (
      <>
        {comment && source.changeComment && (
          <GithubCommentEditor
            key={"edit" + key + row.summary.revision}
            body={row.body}
            viewer={row.summary.viewer}
            commentId={row.id}
            revision={row.summary.revision}
            busy={busy}
            onEdit={row.canUpdate ? change : undefined}
            onDelete={row.canDelete ? change : undefined}
          />
        )}
        <CommentReactions
          key={key + row.summary.revision}
          commentId={row.id}
          summary={row.summary}
          subject={comment ? "comment" : "issue"}
          author={row.author}
          busy={busy}
          onAction={source.react ? change : undefined}
        />
      </>
    );
  };
}
