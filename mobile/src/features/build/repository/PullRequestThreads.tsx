import { relativeTime } from "@misty/core/git/forgeWords";
import type { ReviewThread } from "@misty/core/git/repositoryRequests";
import { capturedPatch } from "@misty/agent-kit/turns/turnReview";
import { threadLabel, wholeHunk } from "@misty-ui/shared/review";
import {
  Badge,
  Button,
  ConfirmSheet,
  DiffBlock,
  Field,
  Markdown,
  Notice,
  Press,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";
import { useState } from "react";
import { View } from "react-native";
import { useWorkspaceFolder } from "@/features/build/workspaces/projects";
import { askWorkspace, useAsked, useDoing, workspaceChanged } from "@/state/asked";
import { useWorkspace } from "./AskedPage";
import { Byline } from "./Byline";
import { CommentAnswers } from "./CommentAnswers";
import { forgeAt, notesChanged, targetOf } from "./reviewStore";

type Pull = { number: number; url: string; headSha: string };
const copy = (text: string) => void Clipboard.setStringAsync(text);

/** What reviewers wrote on lines of the code. */
export function Threads(props: { pull: Pull; workspaceId: string }) {
  return (
    <View className="gap-2">
      <SectionHeading title="Discussions" />
      <ThreadPage {...props} cursor={null} />
    </View>
  );
}

/** They come a page at a time, and each page draws the one after it. */
function ThreadPage({
  pull,
  workspaceId,
  cursor,
}: {
  pull: Pull;
  workspaceId: string;
  cursor: string | null;
}) {
  const { computer } = useWorkspace(workspaceId);
  const { folder } = useWorkspaceFolder(workspaceId);
  const { answer, problem, reload } = useAsked(computer?.id, "pulls.threads", {
    workspace: workspaceId,
    ...pull,
    cursor,
  });
  const [more, setMore] = useState(false);
  if (!answer)
    return problem ? (
      <Notice
        tone="error"
        message={problem}
        action={{ label: "Try again", onPress: () => void reload() }}
        className="mx-3"
      />
    ) : (
      <Text tone="muted" className="px-4">
        Reading the discussions
      </Text>
    );
  if (!answer.threads.length && !cursor && !answer.next)
    return (
      <Text tone="muted" className="px-4">
        No comments on the code yet.
      </Text>
    );
  return (
    <>
      {answer.threads.map((thread) => (
        <Thread
          key={thread.id}
          thread={thread}
          folder={folder}
          pull={pull}
          cursor={cursor}
          workspaceId={workspaceId}
        />
      ))}
      {!answer.next ? null : more ? (
        <ThreadPage pull={pull} workspaceId={workspaceId} cursor={answer.next} />
      ) : (
        <Button
          variant="quiet"
          label="Show more"
          className="self-center"
          onPress={() => setMore(true)}
        />
      )}
    </>
  );
}

function Thread({
  thread,
  folder,
  pull,
  cursor,
  workspaceId,
}: {
  thread: ReviewThread;
  /** Its project, once the computer said where it is. */ folder?: string;
  pull: Pull;
  cursor: string | null;
  workspaceId: string;
}) {
  const [open, setOpen] = useState(!thread.resolved);
  const [replying, setReplying] = useState(false);
  const [body, setBody] = useState("");
  const { doing, problem, run } = useDoing();
  const target = { ...pull, cursor, thread: thread.id, revision: thread.revision };
  // What it changed is read again, also when it failed part of the way.
  const told = (work: Promise<unknown>) =>
    work.finally(() => {
      workspaceChanged(workspaceId);
      notesChanged(pull.url);
    });
  const settle = () =>
    void run("settle", async () => {
      await askWorkspace(workspaceId, "pulls.thread", {
        ...target,
        action: { kind: thread.resolved ? "reopen" : "resolve" },
      });
      notesChanged(pull.url);
      setOpen(thread.resolved);
    });
  return (
    <View className="mx-3 overflow-hidden rounded-xl bg-row-hover">
      <Press
        scrolls
        wash="bg-row-active"
        accessibilityLabel={`${threadLabel(thread)}, ${thread.resolved ? "resolved, " : ""}${thread.comments.length === 1 ? "1 comment" : `${thread.comments.length} comments`}`}
        accessibilityState={{ expanded: open }}
        className="min-h-10 flex-row items-center gap-2 px-3 py-1.5"
        onPress={() => setOpen(!open)}
      >
        <Text oneLine ellipsizeMode="head" size="meta" weight="medium" className="min-w-0 flex-1">
          {threadLabel(thread)}
        </Text>
        {thread.outdated ? <Badge label="Outdated" className="self-center" /> : null}
        {thread.resolved ? <Badge label="Resolved" tone="green" className="self-center" /> : null}
      </Press>
      {open ? (
        <View className="gap-3 px-3 pt-1 pb-3">
          {thread.hunk ? (
            <DiffBlock input={capturedPatch(thread.path, wholeHunk(thread.hunk))} last={8} />
          ) : null}
          {thread.comments.map((comment, index) => (
            <View key={comment.id ?? index} className="gap-1.5">
              <Byline author={comment.author} words={relativeTime(comment.createdAt)} />
              <Markdown text={comment.body} onCopy={copy} />
              {/* GitLab’s come without them. */}
              {comment.id && comment.reactions && folder ? (
                <CommentAnswers
                  id={comment.id}
                  body={comment.body}
                  summary={comment.reactions}
                  canUpdate={comment.reactions.canUpdate}
                  where="the pull request"
                  onReact={(change) =>
                    told(forgeAt(folder).reviewReaction(targetOf(pull), cursor, thread.id, change))
                  }
                  onChange={async (change) => {
                    if (change.kind === "edit")
                      await told(
                        forgeAt(folder).editReviewComment(targetOf(pull), cursor, thread.id, {
                          commentId: change.commentId,
                          revision: change.revision,
                          body: change.body,
                        }),
                      );
                  }}
                />
              ) : null}
            </View>
          ))}
          {thread.moreReplies ? (
            <Text size="meta" tone="muted">
              There are more replies on the pull request’s own page.
            </Text>
          ) : null}
          {problem ? <Notice tone="error" message={problem} /> : null}
          <View className="flex-row justify-end gap-2">
            <Button label="Reply" onPress={() => setReplying(true)} />
            <Button
              label={thread.resolved ? "Reopen" : "Resolve"}
              busy={Boolean(doing)}
              onPress={settle}
            />
          </View>
        </View>
      ) : null}
      <ConfirmSheet
        open={replying}
        onClose={() => setReplying(false)}
        title="Reply"
        body={threadLabel(thread)}
        confirm="Reply"
        disabled={!body.trim()}
        onConfirm={async () => {
          await askWorkspace(workspaceId, "pulls.thread", {
            ...target,
            action: { kind: "reply", body: body.trim() },
          });
          notesChanged(pull.url);
          setBody("");
        }}
      >
        <Field
          label="Reply"
          multiline
          value={body}
          onChangeText={setBody}
          className="max-h-48 min-h-24"
        />
      </ConfirmSheet>
    </View>
  );
}
